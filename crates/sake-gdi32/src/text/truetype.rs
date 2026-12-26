//! TrueType のフォントの計測とグリフの描画: 選んだフォントがメモリのフォント (AddFontMemResourceEx) のときの
//! GetTextMetricsA・GetCharWidth32A・GetCharABCWidthsA・GetTextExtentPoint32A・GetTextExtentExPointA・GetGlyphOutlineA。
//!
//! ここはフォントの表を読んで渡すだけで、大きさ・計測・走査変換の規則は [`sake_raster::gdi::boxglyph`] にある。
use crate::text::font::Font;
use sake_raster::gdi::boxglyph::{Abc, Asked, Boxes, Columns, Contours, Face, Scale, Windows};
use super::cleartype;
use super::smooth::Smooth;
use crate::text::ttf::{self, Ttf};

/// フォントと要求 (論理フォントの高さ・太さ・斜体) から大きさの情報を作る。
///
/// # 契約
/// - 拒む: hhea が無いか、upm かセルが正でなければ `None`
/// - 後: 大きさの情報 @test(sake::guests gdifont::the_default_host_matches_windows)
pub fn sized(font: &Ttf, logical: &Font) -> Option<Scale> {
    let windows = font.os2.map(|os2| Windows { win_ascent: os2.win_ascent, win_descent: os2.win_descent, average: os2.avg });
    let face = Face { upm: font.upm, head_box: font.head_box, line: font.hhea?, windows };
    Scale::new(face, Asked { height: logical.effective_height(), bold: logical.is_bold(), italic: logical.is_italic() })
}

/// TEXTMETRIC のフォントによる欄 ([`Scale::metrics`])。
///
/// # 契約
/// - 拒む: 大きさが決まらなければ `None`
/// - 後: 測った規則の各欄 @test(sake::guests gdifont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
pub fn metrics(font: &Ttf, logical: &Font) -> Option<[i64; 9]> {
    sized(font, logical)?.metrics(logical.weight())
}

/// 符号位置の文字の幅 ([`glyph_width`])。面に無い文字は 0 番のグリフの幅。
///
/// # 契約
/// - 拒む: 大きさが決まらなければ `None`
/// - 後: 文字の幅 @test(sake::guests gdifont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
pub fn width(font: &Ttf, logical: &Font, cp: u32) -> Option<i64> {
    glyph_width(font, logical, ttf::glyph_of(font, cp))
}

/// グリフの幅 (GetCharWidth32A・GetCharWidthI)。
///
/// # 契約
/// - 拒む: 大きさが決まらなければ `None`
/// - 後: グリフの幅 (番号が無ければ 0) @test(sake::guests textwide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
pub(super) fn glyph_width(font: &Ttf, logical: &Font, glyph: u16) -> Option<i64> {
    let z = sized(font, logical)?;
    z.width(font.advances.get(usize::from(glyph)).copied().unwrap_or(0))
}

/// GetCharABCWidthsA の 1 文字 (GetCharABCWidthsI の 1 グリフ) の答え。
///
/// # 契約
/// - 拒む: 大きさが決まらないか、フォントに無い番号なら `None`
/// - 後: (a, b, c)。輪郭が無いか、上がりと下がりの外なら空の矩形 (a 0・b 1・c w-1) @test(sake::guests gdifont::the_default_host_matches_windows) @test(sake::guests textwide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
pub(super) fn abc(font: &Ttf, logical: &Font, glyph: u16, smooth: Smooth) -> Option<(i64, i64, i64)> {
    let z = sized(font, logical)?;
    let w = glyph_width(font, logical, glyph)?;
    let Some((bounds, points)) = font.glyphs.get(usize::from(glyph))? else {
        return Some((0, 1, w.checked_sub(1)?));
    };
    let Some(reach) = z.reach(Contours { bounds: *bounds, points })? else {
        return Some((0, 1, w.checked_sub(1)?));
    };
    let (left, right) = smooth.columns(reach.low, reach.high)?;
    let Abc { a, b, c } = z.abc(w, Columns { left, right })?;
    Some((a, b, c))
}

/// グリフの矩形の列。グリフが無ければ空。
///
/// # 契約
/// - 後: 矩形でない輪郭があれば `None` @test(sake::guests gdidraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn boxes(font: &Ttf, glyph: u16) -> Option<Boxes> {
    match font.glyphs.get(usize::from(glyph))? {
        Some((_, contours)) => Boxes::new(contours),
        None => Boxes::new(&[]),
    }
}

/// GetGlyphOutlineA (GGO_BITMAP) の答え。
pub struct Outline {
    /// ビットマップのバイト数 (必要な大きさ)。
    pub need: usize,
    /// 黒い箱の幅。
    pub bx: i64,
    /// 黒い箱の高さ。
    pub by: i64,
    /// 原点の x。
    pub ox: i64,
    /// 原点の y。
    pub oy: i64,
    /// 文字の進み。
    pub inc: i64,
    /// ビットマップ (上から下の行で DWORD に揃える)。
    pub bits: Vec<u8>,
}

/// GetGlyphOutlineA (GGO_BITMAP) の答え: (ビットマップの大きさ、黒い箱の幅と高さ、原点、進み、ビットマップ)。
///
/// # 契約
/// - 拒む: 大きさの決まらないフォント、[`Scale::bitmap`] の拒むもの
/// - 後: 測った規則の答え @test(sake::guests gdifont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
pub fn glyph_outline(font: &Ttf, logical: &Font, cp: u32) -> Option<Outline> {
    let z = sized(font, logical)?;
    let boxes = boxes(font, ttf::glyph_of(font, cp))?;
    let inc = width(font, logical, cp)?;
    let bitmap = z.bitmap(&boxes)?;
    Some(Outline { need: bitmap.bits.len(), bx: bitmap.width, by: bitmap.rows, ox: bitmap.left, oy: bitmap.top, inc, bits: bitmap.bits })
}

/// 番号 `glyph` のグリフが灯す画素 (升目の座標。ベースラインから上向きの y)。大きさの計算 `z` は文字列の中で使い回す。
///
/// # 契約
/// - 前: `z` はこのフォントと論理フォントの `sized` @type(Ttf, Font)
/// - 拒む: なし
/// - 後: 灯す画素の集合 (走査変換できなければ `None`) @test(sake::guests gdidraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub fn glyph_pixels(font: &Ttf, z: &Scale, glyph: u16) -> Option<Vec<(i64, i64)>> {
    z.pixels(&boxes(font, glyph)?)
}

/// 番号 `glyph` のグリフの ClearType の濃さの像。gasp も prep も無い書き手のフォントは、格子に合わせず縦横を平滑化し、細い所を補わない
/// (Windows 実機 guest/dxmenu.golden の文字の画素)。
///
/// # 契約
/// - 前: `z` はこのフォントの `sized` @type(Ttf)
/// - 拒む: 斜体の合成 (測っていない)、走査変換できないグリフなら `None`
/// - 後: [`cleartype::image`] の像 @test(sake::guests dxmenu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(super) fn glyph_image(font: &Ttf, z: &Scale, glyph: u16) -> Option<cleartype::Image> {
    if z.italic() {
        return None;
    }
    let glyph = font.glyphs.get(usize::from(glyph))?;
    let contours: Vec<Vec<ttf::OutlinePoint>> = glyph.iter().flat_map(|(_, contours)| contours).map(|contour| contour.iter().map(|(x, y)| ttf::OutlinePoint { x: *x, y: *y, on: true }).collect()).collect();
    cleartype::image(&contours, font.upm, |_| Some(cleartype::Dropout::Off), u32::try_from(z.ppem()).ok()?, z.bold())
}
