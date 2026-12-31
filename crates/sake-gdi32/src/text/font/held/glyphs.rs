//! 持つフォントの、字の番号の一字の黒い箱と画素 (d3dx9 の ID3DXFont)。
//!
//! 論理フォントが ANTIALIASED_QUALITY の機械のフォントの、ExtTextOutW(ETO_GLYPH_INDEX) で白を黒に描いた画素と、
//! GetGlyphOutlineW(GGO_METRICS) の黒い箱 (Windows、`glyphs/measured.txt`)。埋め込みのビットマップのある大きさで gasp が
//! 灰色にしなければその点、他は灰色の滑らかさの命令の輪郭の、横と縦 4 の標本の濃さ。

use sake_font::strike::Dot;
use sake_gdi32_core::indexed::{Inked, gray};
use sake_shape::substituted;
use sake_num::{Absent, OrAbsent as _};
use sake_geom::{Point, Rect, Size};

use super::HeldFont;
use crate::Gdi;
use sake_gdi32_core::scaling::{Rows, Span};
use sake_gdi32_core::glyphform::{self, Form, LineBox, Shade};
use sake_gdi32_core::glyphoutline;
use sake_gdi32_core::shaping::machine_kerns;
use crate::text::{TextDc, system, sysfont_of};

#[cfg(test)]
mod tests;

/// 字の形の箱と、濃さ `level` で直した画素。
fn inked(form: &Form, level: impl Fn(u8) -> u8) -> Option<Inked> {
    let narrow = |value: i64| i32::try_from(value).ok();
    let size = Size { width: narrow(form.width)?, height: narrow(form.height)? };
    let origin = Point { x: narrow(form.left)?, y: narrow(form.top)? };
    Some(Inked { size, origin, levels: form.visible()?.iter().flatten().map(|covered| level(*covered)).collect() })
}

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

/// 行の寸法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldLine {
    /// tmHeight。
    pub height: i32,
    /// tmAscent。
    pub ascent: i32,
    /// tmAveCharWidth。
    pub average: i32,
}

/// 一字の画素。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlyphPixels {
    /// 基線のペンの位置を原点にした、画素の範囲 (縦は下が正)。
    pub area: Rect<i32>,
    /// `area` の行ごとの、白を黒に描いた濃さ (0 は塗らない)。
    pub levels: Vec<u8>,
}

impl Gdi {
    /// `held` のフォントの面とその大きさ。
    fn held_face(&self, held: HeldFont) -> Option<system::Sized<'_>> {
        let (face, logical) = sysfont_of(self, TextDc::new(self, "ID3DXFont", held.dc).ok()?)?;
        system::sized(&self.system, face, logical).ok()
    }

    /// `held` のフォントの文字 `unit` のグリフの番号 (GetGlyphIndicesW。面に無い字は 0)。
    ///
    /// # 契約
    /// - 拒む: DC が無いか機械のフォントでなければ `None`
    /// - 後: 面の対応のグリフ @test(sake::guests d3dxglyph::the_default_host_matches_windows)
    #[must_use]
    pub fn held_glyph_index(&self, held: HeldFont, unit: u16) -> Option<GlyphIndex> {
        Some(GlyphIndex(self.held_face(held)?.face.glyph_of(u32::from(unit)).absent(Absent::NotFound, 0)))
    }

    /// `held` のフォントの tmHeight と tmAscent。TEXTMETRIC の文字の範囲を測っていないフォントでも答える。
    ///
    /// # 契約
    /// - 拒む: DC が無いか機械のフォントでない、[`system::metrics`] の拒むもの、なら `None`
    /// - 後: GetTextMetricsW の tmHeight と tmAscent @test(sake::guests d3dxglyph::the_default_host_matches_windows)
    #[must_use]
    pub fn held_line(&self, held: HeldFont) -> Option<HeldLine> {
        let (face, logical) = sysfont_of(self, TextDc::new(self, "ID3DXFont", held.dc).ok()?)?;
        let metrics = system::metrics(&self.system, face, logical).ok()?;
        Some(HeldLine { height: Rows { ascent: metrics.ascent, descent: metrics.descent }.height()?, ascent: metrics.ascent, average: metrics.average })
    }

    /// `held` のフォントの文字 `unit` の送り幅 (画素)。面に無い字は 0。
    ///
    /// # 契約
    /// - 拒む: DC が無いか機械のフォントでない、[`system::advance`] の拒むもの (面の対応にある字)、なら `None`
    /// - 後: [`system::advance`] の幅 @test(sake::guests d3dxdraw::the_default_host_matches_windows)
    #[must_use]
    pub fn held_advance(&self, held: HeldFont, unit: u16) -> Option<i32> {
        if self.held_glyph_index(held, unit)? == GlyphIndex(0) {
            return Some(0);
        }
        let (face, logical) = sysfont_of(self, TextDc::new(self, "ID3DXFont", held.dc).ok()?)?;
        system::advance(&self.system, face, logical, u32::from(unit)).ok()
    }

    /// `held` のフォントで、`units` の字ごとに黒い箱が送り幅をはみ出すか (GetCharABCWidths の A か C が負)。
    ///
    /// # 契約
    /// - 拒む: DC が無いか機械のフォントでない、[`Gdi::held_advance`] か [`Gdi::held_glyph_box`] の拒む字があれば `None`
    /// - 後: 制御文字でない字は A か C が負か、他は偽 @test(sake::guests d3dxjoin::the_default_host_matches_windows)
    #[must_use]
    pub fn held_overhangs(&self, held: HeldFont, units: &[u16]) -> Option<Vec<bool>> {
        let mut found = Vec::new();
        for &unit in units {
            if unit < u16::from(b' ') {
                found.push(false);
                continue;
            }
            let boxed = self.held_glyph_box(held, self.held_glyph_index(held, unit)?)?;
            let ink = Span { left: boxed.origin.x, width: boxed.size.width };
            found.push(ink.overhangs(self.held_advance(held, unit)?)?);
        }
        Some(found)
    }

    /// `held` のフォントで、一つの並びのグリフ `glyphs` の進みに足す詰め幅。
    ///
    /// # 契約
    /// - 拒む: DC が無いか機械のフォントでない、GSUB がグリフを置き換える並び、[`machine_kerns`] の拒むもの、なら `None`
    /// - 後: [`machine_kerns`] の数 @test(sake::guests d3dxjoin::the_default_host_matches_windows)
    #[must_use]
    pub fn held_kerns(&self, held: HeldFont, glyphs: &[u16]) -> Option<Vec<i32>> {
        let found = self.held_face(held)?;
        let tables = found.file.kerning(found.face)?;
        if let Some(gsub) = tables.gsub {
            let placed = substituted(gsub, tables.gdef, glyphs)?;
            if !placed.iter().map(|placed| placed.glyph).eq(glyphs.iter().copied()) {
                return None;
            }
        }
        machine_kerns(&found, glyphs)
    }

    /// `held` のフォントのグリフ `glyph` の黒い箱と原点。
    ///
    /// # 契約
    /// - 拒む: [`Gdi::shaped`] の拒むものは `None`
    /// - 後: GetGlyphOutlineW(GGO_METRICS | GGO_GLYPH_INDEX) の黒い箱と原点 @test(the_boxes_and_pixels_are_those_of_windows)
    #[must_use]
    pub fn held_glyph_box(&self, held: HeldFont, glyph: GlyphIndex) -> Option<GlyphBox> {
        self.shaped(held, glyph).map(|Inked { size, origin, .. }| GlyphBox { size, origin })
    }

    /// `held` のフォントで、グリフ `glyph` を ExtTextOutW(ETO_GLYPH_INDEX) で黒に白く描いた画素。
    ///
    /// # 契約
    /// - 拒む: [`Gdi::shaped`] の拒むものは `None`
    /// - 後: 黒い箱の範囲の濃さ。点の無い字は範囲も空 @test(the_boxes_and_pixels_are_those_of_windows)
    #[must_use]
    pub fn held_glyph_pixels(&self, held: HeldFont, glyph: GlyphIndex) -> Option<GlyphPixels> {
        let inked = self.shaped(held, glyph)?;
        Some(GlyphPixels { area: inked.area()?, levels: inked.levels })
    }

    /// 箱と濃さ。
    ///
    /// # 契約
    /// - 拒む: DC が無いか機械のフォントでない、ANTIALIASED_QUALITY でない、[`system::metrics`]・[`system::sized`]・[`glyphoutline::grayed`] の拒むもの、太字、埋め込みのビットマップを引けない、なら `None`
    /// - 後: 埋め込みのビットマップを描く大きさ ([`system::draws_strike`]) は点が 255、他は灰色の形の濃さ @test(the_boxes_and_pixels_are_those_of_windows)
    fn shaped(&self, held: HeldFont, GlyphIndex(glyph): GlyphIndex) -> Option<Inked> {
        let (face, logical) = sysfont_of(self, TextDc::new(self, "ID3DXFont", held.dc).ok()?)?;
        if logical.quality() != glyphoutline::ANTIALIASED_QUALITY {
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
            if let Ok(dots) = strikes.dots(ppem, glyph) {
                let bearing = Point { x: dots.left, y: dots.top };
                return Inked::struck(Size { width: dots.width, height: dots.height }, bearing, |dot| dots.lit(Dot { x: dot.x, y: dot.y }));
            }
            // ビットマップの無い字 (.notdef など) は、輪郭を白黒で描く (guest/d3dxglyph.golden)。
            let hinted = found.file.hinted(found.face, glyph, found.size)?;
            if hinted.contours.iter().all(Vec::is_empty) {
                return Some(Inked::blank());
            }
            let lines = LineBox::from(Rows { ascent: metrics.ascent, descent: metrics.descent });
            return inked(&glyphform::form(&hinted, Shade::Bit, false, lines)?, |covered| if covered == 0 { 0 } else { u8::MAX });
        }
        let lines = LineBox::from(Rows { ascent: metrics.ascent, descent: metrics.descent });
        let (form, _) = glyphoutline::grayed(&found, glyph, Shade::Of16, lines).ok()?;
        match form {
            Some(form) => inked(&form, gray),
            None => Some(Inked::blank()),
        }
    }
}
