//! 描画のバッファの純な規則: 画素の形、大きさ、写す四角、画素の変え方。

use sake_save::Save;
use sake_raster::geom::{Rect, Size};
use sake_winapi::word::Word;

/// 32 ビットの BP_PAINTPARAMS の大きさ。
pub const PARAMS_SIZE: u32 = 16;
/// 64 ビットの BP_PAINTPARAMS の大きさ (二つの番地の欄が 8 バイト)。
pub const WIDE_PARAMS_SIZE: u32 = 24;

/// 読んだ BP_PAINTPARAMS。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    /// cbSize が、呼んだ幅の構造体の大きさか。
    pub sized: bool,
    /// prcExclude (省くなら 0)。
    pub exclude: u32,
    /// pBlendFunction (省くなら 0)。
    pub blend: u32,
}

/// 幅 `word` の BP_PAINTPARAMS を読む。32 ビットは初めの 16 バイトだけを使う。
///
/// # 契約
/// - 拒む: 上の 32 ビットに値のある番地の欄は `None`
/// - 後: cbSize が [`PARAMS_SIZE`] か [`WIDE_PARAMS_SIZE`] かと、二つの番地 @test(params_are_read_at_both_widths)
#[must_use]
pub const fn params(word: Word, bytes: [u8; 24]) -> Option<Params> {
    let [s0, s1, s2, s3, _, _, _, _, e0, e1, e2, e3, m0, m1, m2, m3, b0, b1, b2, b3, h0, h1, h2, h3] = bytes;
    let size = u32::from_le_bytes([s0, s1, s2, s3]);
    let exclude = u32::from_le_bytes([e0, e1, e2, e3]);
    let middle = u32::from_le_bytes([m0, m1, m2, m3]);
    match word {
        Word::Narrow => Some(Params { sized: size == PARAMS_SIZE, exclude, blend: middle }),
        Word::Wide if middle == 0 && u32::from_le_bytes([h0, h1, h2, h3]) == 0 => {
            Some(Params { sized: size == WIDE_PARAMS_SIZE, exclude, blend: u32::from_le_bytes([b0, b1, b2, b3]) })
        }
        Word::Wide => None,
    }
}

/// 最初の描画のバッファのハンドル (値はゲストが見比べるだけで、読みに行かない)。
const FIRST: u32 = 0x00D8_0008;
/// 次のハンドルまでの差。
const STEP: u32 = 8;

/// 前に `begun` 個のバッファを始めたときの、次のバッファのハンドル。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: NULL でなく、前のどのハンドルより大きい @kani(buffered_paint_handles)
#[must_use]
pub const fn handle(begun: u32) -> Option<u32> {
    match begun.checked_mul(STEP) {
        Some(past) => past.checked_add(FIRST),
        None => None,
    }
}

/// BufferedPaintInit の後の、残る呼び出しの数。
///
/// # 契約
/// - 後: 一つ多い数 (あふれは飽和) @kani(buffered_paint_counts) @test(sake::guests bufpaint::the_default_host_matches_windows)
#[must_use]
pub const fn entered(inits: u32) -> u32 {
    inits.saturating_add(1)
}

/// BufferedPaintUnInit の後の、残る呼び出しの数。
///
/// # 契約
/// - 拒む: 残っていなければ `None`
/// - 後: 一つ少ない数 @kani(buffered_paint_counts) @test(sake::guests bufpaint::the_default_host_matches_windows)
#[must_use]
pub const fn left(inits: u32) -> Option<u32> {
    inits.checked_sub(1)
}

/// BP_BUFFERFORMAT。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Form {
    /// BPBF_COMPATIBLEBITMAP。
    Compatible,
    /// BPBF_DIB (下の行から)。
    Dib,
    /// BPBF_TOPDOWNDIB (上の行から)。
    TopDown,
    /// BPBF_TOPDOWNMONODIB (上の行から、白黒)。
    TopDownMono,
}

impl Form {
    /// 白黒 (1 ビット) の画素か。他は 32 ビット。
    ///
    /// # 契約
    /// - 後: BPBF_TOPDOWNMONODIB だけが真 @test(sake::guests bufpaint::the_default_host_matches_windows)
    #[must_use]
    pub const fn mono(self) -> bool {
        matches!(self, Form::TopDownMono)
    }

    /// GetBufferedPaintBits が画素の番地を教えるか。
    ///
    /// # 契約
    /// - 後: BPBF_COMPATIBLEBITMAP だけが教えない @test(sake::guests bufpaint::the_default_host_matches_windows)
    #[must_use]
    pub const fn lends_bits(self) -> bool {
        match self {
            Form::Compatible => false,
            Form::Dib | Form::TopDown | Form::TopDownMono => true,
        }
    }

    /// 上の行から並ぶか。
    ///
    /// # 契約
    /// - 後: BPBF_TOPDOWNDIB と BPBF_TOPDOWNMONODIB だけが上から @test(sake::guests bufpaint::the_default_host_matches_windows)
    const fn top_down(self) -> bool {
        match self {
            Form::Compatible | Form::Dib => false,
            Form::TopDown | Form::TopDownMono => true,
        }
    }
}

/// 番号 `format` の形。
///
/// # 契約
/// - 拒む: 0 から 3 でなければ `None` @kani(buffered_paint_form_and_size)
/// - 後: BP_BUFFERFORMAT の形
#[must_use]
pub const fn form(format: u32) -> Option<Form> {
    match format {
        0 => Some(Form::Compatible),
        1 => Some(Form::Dib),
        2 => Some(Form::TopDown),
        3 => Some(Form::TopDownMono),
        _ => None,
    }
}

/// 四角 `area` のバッファの DIB の幅と高さ (上の行から並ぶなら高さは負)。
///
/// # 契約
/// - 拒む: 空の四角か、大きさが 32 ビットの符号付きに収まらなければ `None` @kani(buffered_paint_form_and_size)
/// - 後: 幅 (白黒なら 32 の倍数へ切り上げる) と高さ @kani(buffered_paint_form_and_size)
#[must_use]
pub fn dib_size(form: Form, area: Rect<i32>) -> Option<Size<i32>> {
    if area.is_empty() {
        return None;
    }
    let width = area.right.checked_sub(area.left)?;
    let height = area.bottom.checked_sub(area.top)?;
    let width = match form {
        Form::TopDownMono => width.checked_add(31)? & !31,
        Form::Compatible | Form::Dib | Form::TopDown => width,
    };
    Some(Size { width, height: if form.top_down() { height.checked_neg()? } else { height } })
}

/// 左右か上下の逆の四角か (BufferedPaintClear と BufferedPaintSetAlpha が断る)。
///
/// # 契約
/// - 後: 左が右より大きいか、上が下より大きければ真 @kani(buffered_paint_turned_is_not_flat)
#[must_use]
pub const fn turned(area: Rect<i32>) -> bool {
    area.left > area.right || area.top > area.bottom
}

/// 写す四角: `area` から `exclude` を除いた残り。
///
/// # 契約
/// - 後: `exclude` の外の `area` の全ての点を一度ずつ含む四角の並び @test(sake::guests bufpaint::the_default_host_matches_windows) @test(the_pieces_cover_the_rest_once)
#[must_use]
pub fn pieces(area: Rect<i32>, exclude: Option<Rect<i32>>) -> Vec<Rect<i32>> {
    let Some(exclude) = exclude else {
        return vec![area];
    };
    wide(area).subtract(wide(exclude)).into_iter().filter_map(narrow).collect()
}

/// 64 ビットの座標にする。
fn wide(rect: Rect<i32>) -> Rect<i64> {
    Rect { left: i64::from(rect.left), top: i64::from(rect.top), right: i64::from(rect.right), bottom: i64::from(rect.bottom) }
}

/// 32 ビットの座標にする。
fn narrow(rect: Rect<i64>) -> Option<Rect<i32>> {
    let side = |value: i64| i32::try_from(value).ok();
    Some(Rect { left: side(rect.left)?, top: side(rect.top)?, right: side(rect.right)?, bottom: side(rect.bottom)? })
}

/// 画素の変え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// 0 にする。
    Erase,
    /// 上の 8 ビットを替える。
    Alpha(u8),
}

impl Change {
    /// 形 `form` の画素を変えられるか。
    ///
    /// # 契約
    /// - 後: 上の 8 ビットは、番地を答えない装置のビットマップと白黒の画素では替えられない @test(sake::guests bufpaint::the_default_host_matches_windows) @test(sake::guests bufwindow::the_default_host_matches_windows)
    #[must_use]
    pub const fn fits(self, form: Form) -> bool {
        match (self, form) {
            (Change::Alpha(_), Form::Compatible | Form::TopDownMono) => false,
            (Change::Erase, Form::Compatible | Form::Dib | Form::TopDown | Form::TopDownMono) | (Change::Alpha(_), Form::Dib | Form::TopDown) => true,
        }
    }

    /// 画素 `raw` を変えた値。
    ///
    /// # 契約
    /// - 後: 0 にするか、下の 24 ビットを残して上の 8 ビットを替える @kani(buffered_paint_change_keeps_the_colour)
    #[must_use]
    pub const fn raw(self, raw: u32) -> u32 {
        match self {
            Change::Erase => 0,
            Change::Alpha(alpha) => {
                let [blue, green, red, _] = raw.to_le_bytes();
                u32::from_le_bytes([blue, green, red, alpha])
            }
        }
    }
}

pub mod calls;
pub mod paints;
pub mod queries;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
