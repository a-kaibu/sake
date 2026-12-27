//! 並べた文字列: 書体ごとの字の幅と像を読み、`sake_gdi32_core::typeset` に並べさせる。


use super::super::cleartype;
use super::super::font::Font;
use super::super::raster::{Cell, Raster, linked};
use super::super::strike::Dots;
use super::super::ttf::Ttf;
use super::super::sysface::FontFile;
use super::super::{system, truetype};
use super::Smoothing;
use sake::end::End;
use sake::win::api::unsupported;
use crate::cases::Gdi32Case;
use sake_gdi32_core::typeset::{self, Bitmap, Blend, Setting, Solid, Spacing};
use sake_geom::Point;

pub(super) use sake_gdi32_core::typeset::{Laid, Marks, Pace};

/// 幅 `width` の文字を、文字の間隔 `extra` で描く時の進み。
///
/// # 契約
/// - 後: [`typeset::spaced`] @test(sake::guests textpace::the_default_host_matches_windows)
pub(in crate::text) const fn spaced(width: i64, extra: i64) -> i64 {
    typeset::spaced(Spacing { width, extra })
}

/// メモリのフォントのグリフの列 `glyphs` を並べる。
///
/// # 契約
/// - 拒む: 大きさの決まらないフォント、進みの列が短いか和の溢れ、走査変換できないグリフなら `End`
/// - 後: 文字ごとの進みで並べたグリフの画素 (行の範囲の外は除く) と、文字の範囲の背景。ClearType の品質で [`Smoothing::Font`] なら [`blended_line`] の並び @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests textoutw::the_default_host_matches_windows)
pub(super) fn memory_line(api: &'static str, ttf: &Ttf, logical: &Font, glyphs: &[u16], extra: i64, pace: &Pace, smoothing: Smoothing) -> Result<Laid, End> {
    let unsized_font = || unsupported(api, Gdi32Case::FontSizeUndetermined);
    let widths = glyphs.iter().map(|&glyph| truetype::glyph_width(ttf, logical, glyph)).collect::<Option<Vec<i64>>>().ok_or_else(unsized_font)?;
    let pens = pace.pens(&widths, extra).ok_or(unsupported(api, Gdi32Case::TooWide))?;
    let [height, ascent, ..] = truetype::metrics(ttf, logical).ok_or_else(unsized_font)?;
    let size = truetype::sized(ttf, logical).ok_or_else(unsized_font)?;
    let undrawn = || unsupported(api, Gdi32Case::GlyphNotScanConvertible);
    if smoothing == Smoothing::Font && system::CLEARTYPE_QUALITIES.contains(&logical.quality()) {
        let images = glyphs.iter().map(|&glyph| truetype::glyph_image(ttf, &size, glyph)).collect::<Option<Vec<cleartype::Image>>>().ok_or_else(undrawn)?;
        return Ok(blended_line(&images, &pens, Setting { ascent, height }));
    }
    let (low, high) = size.clip_rows();
    let rows = low..high;
    let mut solid = Solid::new(&pens, Setting { ascent, height });
    for (&glyph, &pen) in glyphs.iter().zip(pens.at()) {
        for (column, row) in truetype::glyph_pixels(ttf, &size, glyph).ok_or_else(undrawn)? {
            solid.raised(pen, Point { x: column, y: row }, &rows);
        }
    }
    Ok(solid.finish(&pens))
}

/// 点の文字のフォントの文字列 `text` を並べる。
///
/// # 契約
/// - 拒む: [`Raster::cells`] の拒む字、[`linked`] の読めない字は `LinkedFontGlyph`、進みの列が短いか和の溢れなら `TooWide`
/// - 後: 文字ごとの進みで並べた字の点と、文字の範囲の背景 @test(sake::guests stockfont::the_default_host_matches_windows)
pub(super) fn raster_line(api: &'static str, files: &[FontFile], font: &Raster, text: &[u8], extra: i64, pace: &Pace) -> Result<Laid, End> {
    let (mut widths, mut glyphs) = (Vec::new(), Vec::new());
    let [height, ascent, ..] = font.longs;
    for (cell, _) in font.cells(text).map_err(|case| unsupported(api, case))? {
        widths.push(cell.step());
        glyphs.push(match cell {
            Cell::Own(letter) => letter.lit.clone(),
            Cell::Linked(code) => linked(files, code, ascent).ok_or(unsupported(api, Gdi32Case::LinkedFontGlyph))?,
            Cell::Elsewhere => return Err(unsupported(api, Gdi32Case::LinkedFontGlyph)),
            Cell::Nothing => Vec::new(),
        });
    }
    let pens = pace.pens(&widths, extra).ok_or(unsupported(api, Gdi32Case::TooWide))?;
    Ok(Laid { ascent, ..lit_line(&glyphs, &pens, Setting { ascent: 0, height }) })
}

/// 機械のフォントの文字の並び `line` を、画素の決め方ごとに並べる。
///
/// # 契約
/// - 拒む: 進みの列が短いか、和が溢れれば `None`
/// - 後: [`dotted_line`]・[`blended_line`]・[`lit_line`] の並び @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests textstrike::the_default_host_matches_windows) @test(sake::guests widefont_matches_japanese_windows) @test(sake::guests textoutg::the_default_host_matches_windows)
pub(super) fn arranged(line: &system::Line, extra: i64, pace: &Pace) -> Option<Laid> {
    let setting = Setting { ascent: i64::from(line.ascent), height: i64::from(line.height) };
    let widths: Vec<i64> = line.steps.iter().copied().map(i64::from).collect();
    let pens = pace.pens(&widths, extra)?;
    Some(match &line.letters {
        system::Letters::Dots(glyphs) => dotted_line(glyphs, &pens, setting),
        system::Letters::Images(glyphs) => blended_line(glyphs, &pens, setting),
        system::Letters::Lit(glyphs) => lit_line(glyphs, &pens, setting),
    })
}

/// 埋め込みのビットマップを並べる。
///
/// # 契約
/// - 後: ペンの位置に並べたビットマップの点 (行の高さの外は除く) と、文字の範囲の背景 @test(sake::guests textstrike::the_default_host_matches_windows) @test(sake::guests textpace::the_default_host_matches_windows)
fn dotted_line(glyphs: &[Dots], pens: &typeset::Pens, setting: Setting) -> Laid {
    let mut solid = Solid::new(pens, setting);
    for (glyph, &pen) in glyphs.iter().zip(pens.at()) {
        let (before, width) = glyph.inked();
        let bitmap = Bitmap { left: i64::from(glyph.left), top: i64::from(glyph.top), inked_from: i64::from(before), inked_width: i64::from(width) };
        let mut lit = Vec::new();
        for row in 0..glyph.height {
            for column in 0..glyph.width {
                if glyph.lit(sake_font::strike::Dot { x: column, y: row }) {
                    lit.push(Point { x: i64::from(column), y: i64::from(row) });
                }
            }
        }
        solid.bitmap(pen, bitmap, &lit);
    }
    solid.finish(pens)
}

/// 濃さの像を並べる。
///
/// # 契約
/// - 後: ペンの位置に並べたグリフの濃さと背景 ([`Blend`]) @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests textpace::the_default_host_matches_windows)
fn blended_line(glyphs: &[cleartype::Image], pens: &typeset::Pens, setting: Setting) -> Laid {
    let mut blend = Blend::new(pens, setting);
    for (image, &pen) in glyphs.iter().zip(pens.at()) {
        let (from, to) = image.columns();
        blend.image(pen, from..to, &image.lit());
    }
    blend.finish(pens)
}

/// 灯す画素の (列, 行) の列を並べる。
///
/// # 契約
/// - 後: ペンの位置に並べた画素 (行の高さの外は除く) と、文字の範囲の背景 @test(sake::guests widefont_matches_japanese_windows)
fn lit_line(glyphs: &[Vec<(i64, i64)>], pens: &typeset::Pens, setting: Setting) -> Laid {
    let mut solid = Solid::new(pens, setting);
    for (lit, &pen) in glyphs.iter().zip(pens.at()) {
        for &(column, row) in lit {
            solid.lit(pen, Point { x: column, y: row });
        }
    }
    solid.finish(pens)
}
