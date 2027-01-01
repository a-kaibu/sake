//! GDI のテキスト描画: TextOutA・TextOutW と、ExtTextOutA・ExtTextOutW。選んだフォントがメモリのフォント
//! (AddFontMemResourceEx) のときの画素の規則は Windows 実機 (guest/gdidraw.golden) で測った:
//!
//! - 画素はグリフのアウトラインの走査変換 。文字の色で、クリップと面の範囲で切る。
//! - 揃え: TA_RIGHT なら x から幅を引き、TA_CENTER なら半分 (奇数の幅は大きい方、guest/textpace.golden) を引く。TA_BOTTOM なら
//!   y から高さを、TA_BASELINE なら上がりを引く。
//! - 不透明 (OPAQUE) なら文字の範囲 (x, y, 幅, 高さ) を先に背景の色で塗る。
//! - ETO_OPAQUE は、文字の範囲を塗る前に渡した矩形も背景で塗り (角はどちらの順でも)、ETO_CLIPPED は
//!   文字と文字の範囲の背景を矩形で切る (guest/textoutw.golden)。dx の列は文字ごとのペンの進みを取り替える (進みの列)。
//!
//! 機械のフォント (MS ゴシック) は ClearType で描く ([`sake_font::cleartype`]、guest/textsys.golden): 画素の
//! 三色の濃さで文字の色と下の色を混ぜる。不透明の背景は、文字の範囲の左右を 1 画素ずつ広げた矩形と文字の像の列を
//! 合わせた幅で塗る。

use sake_geom::Point;
use sake_winapi::args::{Coord, DataLength, Hdc};
use sake_winapi::error::WinError;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Gdi32Case;
use crate::clipping;
use crate::dc::Hgdi;
use crate::drawing::texts::Remembering;
use crate::drawing::transfer::selects_default_bitmap;
use crate::fonted;
use crate::lettering::{Lettering, is_no_dc, read_bytes, read_units, refused, translated};
use crate::surface::Area;
use crate::textout::{TextLength, text_length};
use crate::smooth::{bytes_trace, text_trace};
use crate::state::Trace;
use crate::family::stock;

mod draw;
mod ext;
mod line;
mod shape;
#[cfg(test)]
mod tests;
mod unseen;

pub use self::draw::{label, label_size};
pub use self::ext::{Frame, ext_text_out_a, ext_text_out_w, glyph_run, Segment, segment_out};
use self::draw::draw_text;
use self::shape::Pace;

/// 文字を描く関数の引くオブジェクトの表: フォントと、画素と、描いた文字の覚え。
pub trait Writer: Lettering + clipping::Table + Remembering {}

impl<T: Lettering + clipping::Table + Remembering + ?Sized> Writer for T {}

/// 文字を描く関数が引数のほかに借りるもの。
pub struct Writing<'a> {
    /// オブジェクトの表。
    pub table: &'a mut dyn Writer,
    /// 文字列と画素を置くゲストのメモリ。
    pub guest: Guest<'a>,
    /// 既定の ANSI コードページ。
    pub code_page: CodePage,
}

/// `TextOutA`・`TextOutW` の引数。
type Arguments = (Hdc, Coord, Coord, Va, DataLength);

pub use crate::look::Smoothing;

/// 背景の形が不透明のときに、文字の後ろを塗る範囲。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Behind {
    /// 並べた文字の範囲 (進みの和の左右 1 画素先までと、文字の画素の範囲)。
    #[default]
    Own,
    /// 始まりからこの幅まで (ClearType で描くグリフがあれば、左右へ 1 画素ずつ広い)。
    Row(i32),
    /// 塗らない (行の後ろを先に塗った続きの部分)。
    Nothing,
}

/// テキスト描画の選択肢 (ExtTextOut の拡張分)。
pub(crate) struct Opts {
    /// 背景で塗る矩形 (ETO_OPAQUE)。
    pub(super) opaque: Option<Area>,
    /// 文字を切る矩形 (ETO_CLIPPED)。
    pub(super) clip: Option<Area>,
    /// 文字の後ろを塗る範囲。
    pub(super) behind: Behind,
    /// 文字ごとのペンの進み (dx の列)。
    pub(super) pace: Pace,
}

impl Opts {
    /// TextOut の選択肢 (何も無い)。
    pub(super) const PLAIN: Opts = Opts { opaque: None, clip: None, behind: Behind::Own, pace: Pace::Natural };
}

/// 描く文字列。
pub(crate) enum Text {
    /// A の関数のバイト。
    Ansi(Vec<u8>),
    /// W の関数の UTF-16 の単位。
    Wide(Vec<u16>),
    /// 面のグリフの番号 (ETO_GLYPH_INDEX)。
    Glyphs(Vec<u16>),
}

impl Text {
    /// 描く文字が無いか。
    ///
    /// # 契約
    /// - 後: 切れ端が空なら真 @test(sake::guests textkeep::the_default_host_matches_windows)
    pub(super) const fn is_empty(&self) -> bool {
        match self {
            Text::Ansi(bytes) => bytes.is_empty(),
            Text::Wide(units) | Text::Glyphs(units) => units.is_empty(),
        }
    }

    /// 機械のフォントで描くと残る跡。
    ///
    /// # 契約
    /// - 後: 文字は [`text_trace`]、バイトは [`bytes_trace`]。グリフの番号は文字が分からないので [`Trace::Unsettled`] @test(sake::guests textkeep::the_default_host_matches_windows)
    pub(super) fn trace(&self) -> Trace {
        match self {
            Text::Ansi(bytes) => bytes_trace(bytes),
            Text::Wide(units) => text_trace(units),
            Text::Glyphs(_) => Trace::Unsettled,
        }
    }
}

/// 描く文字列のバイト。
///
/// # 契約
/// - 拒む: どのフォントでもなく、既定のビットマップも選んでいなければ `DrawNonMemoryFont`、負の長さ、読めない文字列
/// - 後: `len` バイト @test(sake::guests gdidraw::the_default_host_matches_windows)
fn drawn_bytes(lent: &mut Writing<'_>, dc: u32, text: Va, len: u32) -> Result<Vec<u8>, Halt> {
    let fonts: &dyn Lettering = &*lent.table;
    translated(fonts, dc)?;
    if fonted::memfont(fonts, dc).is_none() && fonted::system_face(fonts, dc).is_none() && fonted::raster(fonts, dc).is_none() && !selects_default_bitmap(&*lent.table, Hdc(dc)) {
        return Err(refused(Gdi32Case::DrawNonMemoryFont));
    }
    read_bytes(&mut lent.guest, text, len)
}

/// GDI の TextOutA: 文字列を描く。
///
/// 実機で測った規則 (guest/gdidraw.golden): NULL の DC は ERROR_INVALID_HANDLE で FALSE。
/// メモリ DC の SYSTEM_FONT と DEFAULT_GUI_FONT は長さ 0 なら、描かず、位置・フォント・最後のエラーを変えずに TRUE
/// (guest/gditextzero.golden)。文字列が NULL でもよい。既存のメモリフォントでの描画とは分ける。
///
/// # 契約
/// - 前: 長さが正なら `text` に長さの分だけゲストのメモリがある
/// - 拒む: 上記の長さ 0 のほかは、メモリのフォントでも機械のフォントでもないフォント、描けない文字と形、負の長さ、読めない文字列、拡大のある装置、走査変換できないグリフ
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。上記の長さ 0 は何も変えず TRUE。それ以外の対応範囲は文字列を描いて TRUE (埋め込みビットマップの大きさの機械のフォントは像の点を置く)。成功で最後のエラーは、空でない文字列なら 0、他は変えない @test(a_null_handle_draws_nothing) @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::guests gditextzero::the_default_host_matches_windows) @test(sake::guests strikes::the_default_host_matches_windows) @test(sake::guests textsys::the_default_host_matches_windows)
/// - 失敗: 描きかけで止まることがある
pub fn text_out_a(mut lent: Writing<'_>, (dc, x, y, text, len): Arguments) -> Result<Answer, Halt> {
    const DEFAULT_GUI_FONT: u32 = 17;
    if dc.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    let stock_memory_dc = lent.table.dc(Hgdi(dc.0)).is_some_and(|state| {
        let font = state.font.handle();
        state.bitmap().is_some() && (lent.table.system_font() == Some(font) || stock(DEFAULT_GUI_FONT) == font)
    });
    match text_length(len.0, stock_memory_dc) {
        TextLength::Negative => return Err(refused(Gdi32Case::NegativeLength)),
        // 文字列も画素も読まず、最後のエラーや DC の状態に触れない。
        TextLength::Skip => return Ok(Answer::new(1)),
        TextLength::Draw => {}
    }
    let bytes = drawn_bytes(&mut lent, dc.0, text, len.0)?;
    let empty = bytes.is_empty();
    draw_text(&mut lent, dc.0, Point { x: i64::from(x.0), y: i64::from(y.0) }, &Text::Ansi(bytes), &Opts::PLAIN)?;
    // 文字を描くと最後のエラーが 0 になる (guest/textsys.golden・guest/textpace.golden。空の文字列では変わらない)。
    Ok(if empty { Answer::new(1) } else { Answer::fail(WinError::SUCCESS, 1) })
}

/// GDI の TextOutW: UTF-16 の文字列を描く。
///
/// # 契約
/// - 拒む: 負の長さ、読めない文字列、描けない DC と文字
/// - 後: 長さ 0 は DC を見ずに TRUE で、最後のエラーは変えない。DC でないハンドルは ERROR_INVALID_HANDLE で FALSE。他は文字列を描いて TRUE で、最後のエラーは 0 @test(a_null_handle_draws_nothing) @test(sake::guests textoutw::the_default_host_matches_windows) @test(sake::guests textoutg::the_default_host_matches_windows) @test(sake::guests japan::widefont::the_japanese_host_matches_windows)
/// - 失敗: 描きかけで止まることがある
pub fn text_out_w(mut lent: Writing<'_>, (dc, x, y, text, len): Arguments) -> Result<Answer, Halt> {
    if len.0 == 0 {
        return Ok(Answer::new(1));
    }
    if is_no_dc(&*lent.table, dc.0) {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    let units = read_units(&mut lent.guest, text, len.0)?;
    draw_text(&mut lent, dc.0, Point { x: i64::from(x.0), y: i64::from(y.0) }, &Text::Wide(units), &Opts::PLAIN)?;
    Ok(Answer::fail(WinError::SUCCESS, 1))
}
