//! ExtTextOutA と ExtTextOutW: 選択肢の矩形・進みの列・グリフの番号を読んで、文字列を描く。usp10 の字の列の描画も同じ道を通る。

use sake_geom::Point;
use sake_winapi::args::{Coord, DataLength, Flags, Hdc};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::{Answer, Halt};

use super::draw::{draw_text, state_of};
use super::shape::Pace;
use super::{Behind, Opts, Text, Writer, Writing, drawn_bytes};
use crate::cases::Gdi32Case;
use crate::colorref::ColorRef;
use crate::dc::{Attributes, Hgdi, Value};
use crate::lettering::{is_no_dc, read_units, refused};
use crate::surface::{Area, Rgb};
use crate::textout::{self, CLIPPED, Corners, GLYPH_INDEX, IGNORE_LANGUAGE, OPAQUE, PAIRS};

/// `ExtTextOutA`・`ExtTextOutW` の引数。
type Arguments = (Hdc, Coord, Coord, Flags, Va, Va, DataLength, Va);

/// ExtTextOut の、文字列の他の引数。
struct Request {
    dc: u32,
    at: Point<i64>,
    options: u32,
    rect: Va,
    len: u32,
    steps: Va,
}

impl Request {
    /// ExtTextOut の、文字列の他の引数から作る。
    fn new((dc, x, y): (Hdc, Coord, Coord), options: Flags, rect: Va, len: DataLength, steps: Va) -> Request {
        Request { dc: dc.0, at: Point { x: i64::from(x.0), y: i64::from(y.0) }, options: options.0, rect, len: len.0, steps }
    }

    /// 選択肢の矩形と進みの列を読む。
    ///
    /// # 契約
    /// - 拒む: 測っていない選択肢なら `OtherTextOutOptions`、読めない矩形・進みの列
    /// - 後: ETO_OPAQUE と ETO_CLIPPED の矩形 (角はどちらの順でも入れ替える。NULL ならどちらも無い) と進みの列 @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::guests textoutw::the_default_host_matches_windows) @test(sake::guests textpace::the_default_host_matches_windows)
    fn read(&self, guest: &mut Guest<'_>) -> Result<Opts, Halt> {
        if !textout::options_known(self.options) {
            return Err(refused(Gdi32Case::OtherTextOutOptions));
        }
        let area = if self.rect.get() == 0 {
            None
        } else {
            let bytes = guest.read_vec(self.rect, 16).or_fault()?.map_err(|_fault| refused(Gdi32Case::UnreadableRectangle))?;
            let mut words = [0; 4];
            for (slot, part) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
                *slot = u32::from_le_bytes(*part);
            }
            let [x0, y0, x1, y1] = words;
            Some(textout::rectangle(Corners { x0, y0, x1, y1 }))
        };
        Ok(Opts { opaque: area.filter(|_| self.options & OPAQUE != 0), clip: area.filter(|_| self.options & CLIPPED != 0), behind: Behind::Own, pace: self.pace(guest)? })
    }

    /// 文字列 `text` を描いて答える。
    ///
    /// # 契約
    /// - 拒む: [`Request::read`]・[`draw_text`] の拒むもの
    /// - 後: 進みの列の無い ETO_PDY は何もせず FALSE。他は選択肢に従って描いて TRUE。最後のエラーは、空でない文字列を ETO_GLYPH_INDEX・ETO_IGNORELANGUAGE・ETO_PDY のどれも無く描くと 0、他は変えない @test(sake::guests textoutw::the_default_host_matches_windows) @test(sake::guests textoutg::the_default_host_matches_windows) @test(sake::guests textpace::the_default_host_matches_windows)
    /// - 失敗: 描きかけで止まることがある
    fn draw(&self, lent: &mut Writing<'_>, text: &Text) -> Result<Answer, Halt> {
        let opts = self.read(&mut lent.guest)?;
        if self.options & PAIRS != 0 && self.steps.get() == 0 {
            return Ok(Answer::new(0));
        }
        draw_text(lent, self.dc, self.at, text, &opts)?;
        let cleared = self.len != 0 && self.options & (GLYPH_INDEX | IGNORE_LANGUAGE | PAIRS) == 0;
        Ok(if cleared { Answer::fail(WinError::SUCCESS, 1) } else { Answer::new(1) })
    }

    /// 進みの列を読む。
    ///
    /// # 契約
    /// - 拒む: 長さが溢れるか、読めない列
    /// - 後: NULL なら文字の幅、ETO_PDY なら横と上への組、他は横の進みの列 @test(sake::guests textpace::the_default_host_matches_windows)
    fn pace(&self, guest: &mut Guest<'_>) -> Result<Pace, Halt> {
        if self.steps.get() == 0 {
            return Ok(Pace::Natural);
        }
        let bytes = textout::pace_bytes(self.len, self.options & PAIRS != 0).ok_or_else(|| refused(Gdi32Case::TooWide))?;
        let bytes = if bytes == 0 { Vec::new() } else { guest.read_vec(self.steps, bytes).or_fault()?.map_err(|_fault| refused(Gdi32Case::UnreadableDx))? };
        Ok(textout::pace_of(&bytes, self.options))
    }
}

/// 背景を塗りながら描く文字列一つ (論理の座標)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    /// 文字を書き始める位置 (TA_UPDATECP の DC では使わない)。
    pub at: Point<i64>,
    /// 先に背景の色で塗る矩形。
    pub opaque: Option<Area>,
    /// 文字のバイト。
    pub bytes: Vec<u8>,
}

/// DC `dc` に `segment` を、ETO_OPAQUE の ExtTextOutA と同じに描く (user32 の TabbedTextOutA が区切りごとに使う)。
///
/// # 契約
/// - 拒む: [`draw_text`] の拒むもの
/// - 後: 矩形を塗ってから DC の属性で文字列を描く @test(sake::guests tabtext::the_default_host_matches_windows)
/// - 失敗: 描きかけで止まることがある
pub fn segment_out(lent: &mut Writing<'_>, dc: u32, Segment { at, opaque, bytes }: Segment) -> Result<(), Halt> {
    let opts = Opts { opaque, clip: None, behind: Behind::Own, pace: Pace::Natural };
    draw_text(lent, dc, at, &Text::Ansi(bytes), &opts)
}

/// GDI の ExtTextOutA: 選択肢つきで文字列を描く。
///
/// # 契約
/// - 前: `text` に長さの分だけゲストのメモリがある。`dx` が NULL でなければ文字の数の INT (ETO_PDY なら組) がある
/// - 拒む: 番号の文字列 (ETO_GLYPH_INDEX)、読めない文字列、描けない DC と文字
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。他は選択肢に従って描いて TRUE (進みの列の無い ETO_PDY は FALSE) @test(a_null_handle_draws_nothing) @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::guests textpace::the_default_host_matches_windows)
/// - 失敗: 描きかけで止まることがある
pub fn ext_text_out_a(mut lent: Writing<'_>, (dc, x, y, options, rect, text, len, steps): Arguments) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    if options.0 & GLYPH_INDEX != 0 {
        return Err(refused(Gdi32Case::OtherTextOutOptions));
    }
    let request = Request::new((dc, x, y), options, rect, len, steps);
    let bytes = drawn_bytes(&mut lent, dc.0, text, len.0)?;
    request.draw(&mut lent, &Text::Ansi(bytes))
}

/// GDI の ExtTextOutW: 選択肢つきで UTF-16 の文字列か、面のグリフの番号の列を描く。
///
/// # 契約
/// - 前: `text` に長さの分だけゲストのメモリがある。`dx` が NULL でなければ文字の数の INT (ETO_PDY なら組) がある
/// - 拒む: 負の長さ、読めない文字列、描けない DC と文字
/// - 後: DC でないハンドルは ERROR_INVALID_HANDLE で FALSE。長さが正で NULL の文字列は何もせず FALSE。他は選択肢に従って描いて TRUE @test(a_null_handle_draws_nothing) @test(sake::guests textoutw::the_default_host_matches_windows) @test(sake::guests textoutg::the_default_host_matches_windows) @test(sake::guests textpace::the_default_host_matches_windows)
/// - 失敗: 描きかけで止まることがある
pub fn ext_text_out_w(mut lent: Writing<'_>, (dc, x, y, options, rect, text, len, steps): Arguments) -> Result<Answer, Halt> {
    if is_no_dc(&*lent.table, dc.0) {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    if text.get() == 0 && len.0 != 0 {
        return Ok(Answer::new(0));
    }
    let request = Request::new((dc, x, y), options, rect, len, steps);
    let units = read_units(&mut lent.guest, text, len.0)?;
    let text = if options.0 & GLYPH_INDEX == 0 { Text::Wide(units) } else { Text::Glyphs(units) };
    request.draw(&mut lent, &text)
}

/// グリフの列を描く範囲と色。
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    /// 背景の色で塗る矩形。
    pub opaque: Option<Area>,
    /// 文字を切る矩形。
    pub clip: Option<Area>,
    /// 文字の色。`None` なら DC の色で描く。
    pub ink: Option<Rgb>,
    /// 背景の色。`None` なら DC の背景の色で塗る。
    pub ground: Option<Rgb>,
    /// 背景が不透明のときに、文字の後ろを塗る範囲。
    pub behind: Behind,
}

/// 位置 `at` に、グリフの列 `glyphs` を進みの列 `steps` で描く (usp10 の描画)。
///
/// # 契約
/// - 拒む: 描けない DC と文字、DC でないハンドル
/// - 後: ETO_GLYPH_INDEX の ExtTextOutW と同じ描画。渡した色と文字の後ろの範囲で描いてから、DC の色を戻す。最後のエラーは変えない @test(a_null_handle_draws_nothing) @test(sake::guests uspdraw::the_default_host_matches_windows) @test(sake::guests uspdrawp::the_default_host_matches_windows)
/// - 失敗: 描きかけで止まることがある
pub fn glyph_run(mut lent: Writing<'_>, dc: Hdc, (x, y): (Coord, Coord), (glyphs, steps): (Vec<u16>, Vec<i32>), frame: Frame) -> Result<(), Halt> {
    let opts = Opts { opaque: frame.opaque, clip: frame.clip, behind: frame.behind, pace: Pace::Across(steps) };
    let old = state_of(&*lent.table, dc.0)?.attributes;
    let mut chosen = old;
    for (which, color) in [(Value::Text, frame.ink), (Value::Background, frame.ground)] {
        if let Some(color) = color {
            chosen.replace(which, ColorRef::of(color).word());
        }
    }
    set_attributes(lent.table, dc, chosen);
    let drawn = draw_text(&mut lent, dc.0, Point { x: i64::from(x.0), y: i64::from(y.0) }, &Text::Glyphs(glyphs), &opts);
    set_attributes(lent.table, dc, old);
    drawn
}

/// DC `dc` の属性を `attributes` にする。
///
/// # 契約
/// - 後: DC でなければ何もしない @test(sake::guests uspdraw::the_default_host_matches_windows)
fn set_attributes(table: &mut dyn Writer, dc: Hdc, attributes: Attributes) {
    if let Some(state) = table.dc_mut(Hgdi(dc.0)) {
        state.attributes = attributes;
    }
}
