//! 持つフォントの、字の番号の一字の黒い箱と画素 (d3dx9 の ID3DXFont)。
//!
//! 論理フォントが ANTIALIASED_QUALITY の機械のフォントの、ExtTextOutW(ETO_GLYPH_INDEX) で白を黒に描いた画素と、
//! GetGlyphOutlineW(GGO_METRICS) の黒い箱 (Windows、`glyphs/measured.txt`)。埋め込みのビットマップのある大きさで gasp が
//! 灰色にしなければその点、他は灰色の滑らかさの命令の輪郭の、横と縦 4 の標本の濃さ。

use sake_font::strike::{Dot, Dots};
use sake_gdi32_core::indexed::gray;
use sake_geom::{Point, Rect, Size};

use super::HeldFont;
use crate::Gdi;
use crate::text::glyphform::{self, Shade};
use crate::text::{TextDc, system, sysfont_of};

#[cfg(test)]
mod tests;

/// 面のグリフの番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlyphIndex(pub u16);

/// GLYPHMETRICS の黒い箱と原点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlyphBox {
    /// gmBlackBoxX と gmBlackBoxY。
    pub size: Size<i32>,
    /// gmptGlyphOrigin: 基線のペンの位置から箱の左上まで (縦は上が正)。
    pub origin: Point<i32>,
}

/// 一字の画素。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlyphPixels {
    /// 基線のペンの位置を原点にした、画素の範囲 (縦は下が正)。
    pub area: Rect<i32>,
    /// `area` の行ごとの、白を黒に描いた濃さ (0 は塗らない)。
    pub levels: Vec<u8>,
}

/// 箱と、箱の行ごとの濃さ。
struct Shaped {
    /// 黒い箱。
    black: GlyphBox,
    /// 箱の行ごとの濃さ。
    levels: Vec<u8>,
}

/// 埋め込みのビットマップの像の、灯る点の範囲の箱と濃さ。像は字の升の全体を持つので、黒い箱は灯る点だけになる。
///
/// # 契約
/// - 拒む: 座標が 32 ビットを超えれば `None`
/// - 後: 灯る点が無ければ [`BLANK`]、他は灯る点を囲む箱と、点が 255 の濃さ @test(the_boxes_and_pixels_are_those_of_windows)
fn struck(dots: &Dots) -> Option<Shaped> {
    let lit: Vec<Dot> = (0..dots.height).flat_map(|y| (0..dots.width).map(move |x| Dot { x, y })).filter(|dot| dots.lit(*dot)).collect();
    let columns = lit.iter().map(|dot| dot.x).min().zip(lit.iter().map(|dot| dot.x).max());
    let Some(((left, right), (top, bottom))) = columns.zip(lit.first().zip(lit.last()).map(|(first, last)| (first.y, last.y))) else {
        return Some(Shaped { black: BLANK, levels: Vec::new() });
    };
    let size = Size { width: i32::from(right.checked_sub(left)?).checked_add(1)?, height: i32::from(bottom.checked_sub(top)?).checked_add(1)? };
    let origin = Point { x: i32::from(dots.left).checked_add(left.into())?, y: i32::from(dots.top).checked_sub(top.into())? };
    let levels = (top..=bottom).flat_map(|y| (left..=right).map(move |x| Dot { x, y })).map(|dot| if dots.lit(dot) { u8::MAX } else { 0 }).collect();
    Some(Shaped { black: GlyphBox { size, origin }, levels })
}

/// 輪郭も点も無い字の箱: 原点の 1 × 1。
const BLANK: GlyphBox = GlyphBox { size: Size { width: 1, height: 1 }, origin: Point { x: 0, y: 0 } };

impl Gdi {
    /// `held` のフォントのグリフ `glyph` の黒い箱と原点。
    ///
    /// # 契約
    /// - 拒む: [`Gdi::shaped`] の拒むものは `None`
    /// - 後: GetGlyphOutlineW(GGO_METRICS | GGO_GLYPH_INDEX) の黒い箱と原点 @test(the_boxes_and_pixels_are_those_of_windows)
    #[must_use]
    pub fn held_glyph_box(&self, held: HeldFont, glyph: GlyphIndex) -> Option<GlyphBox> {
        self.shaped(held, glyph).map(|shaped| shaped.black)
    }

    /// `held` のフォントで、グリフ `glyph` を ExtTextOutW(ETO_GLYPH_INDEX) で黒に白く描いた画素。
    ///
    /// # 契約
    /// - 拒む: [`Gdi::shaped`] の拒むものは `None`
    /// - 後: 黒い箱の範囲の濃さ。点の無い字は範囲も空 @test(the_boxes_and_pixels_are_those_of_windows)
    #[must_use]
    pub fn held_glyph_pixels(&self, held: HeldFont, glyph: GlyphIndex) -> Option<GlyphPixels> {
        let Shaped { black: GlyphBox { size, origin }, levels } = self.shaped(held, glyph)?;
        if levels.is_empty() {
            return Some(GlyphPixels { area: Rect { left: 0, top: 0, right: 0, bottom: 0 }, levels });
        }
        let top = 0i32.checked_sub(origin.y)?;
        let area = Rect { left: origin.x, top, right: origin.x.checked_add(size.width)?, bottom: top.checked_add(size.height)? };
        Some(GlyphPixels { area, levels })
    }

    /// 箱と濃さ。
    ///
    /// # 契約
    /// - 拒む: DC が無いか機械のフォントでない、ANTIALIASED_QUALITY でない、[`system::metrics`]・[`system::sized`]・[`glyphform::grayed`] の拒むもの、太字、埋め込みのビットマップを引けない、なら `None`
    /// - 後: 埋め込みのビットマップを描く大きさ ([`system::draws_strike`]) は点が 255、他は灰色の形の濃さ @test(the_boxes_and_pixels_are_those_of_windows)
    fn shaped(&self, held: HeldFont, GlyphIndex(glyph): GlyphIndex) -> Option<Shaped> {
        let (face, logical) = sysfont_of(self, TextDc::new(self, "ID3DXFont", held.dc).ok()?)?;
        if logical.quality() != glyphform::ANTIALIASED_QUALITY {
            return None;
        }
        let metrics = system::metrics(&self.system, face, logical).ok()?;
        let found = system::sized(&self.system, face, logical).ok()?;
        let ppem = found.size.square()?;
        if found.face.has_strike(ppem) && system::draws_strike(logical.quality(), found.face.grays(ppem)) {
            if found.bold {
                return None;
            }
            let strikes = found.face.bitmaps.and_then(|index| found.file.strikes.get(index))?;
            let dots = strikes.dots(ppem, glyph).ok()?;
            return struck(&dots);
        }
        let lines = (i64::from(metrics.descent).checked_neg()?, i64::from(metrics.ascent));
        let (form, _) = glyphform::grayed(&found, glyph, Shade::Of16, lines).ok()?;
        let Some(form) = form else { return Some(Shaped { black: BLANK, levels: Vec::new() }) };
        let narrow = |value: i64| i32::try_from(value).ok();
        let black = GlyphBox { size: Size { width: narrow(form.width)?, height: narrow(form.height)? }, origin: Point { x: narrow(form.left)?, y: narrow(form.top)? } };
        Some(Shaped { black, levels: form.visible()?.flatten().map(|covered| gray(*covered)).collect() })
    }
}
