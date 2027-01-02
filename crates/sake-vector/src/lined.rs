//! 図形の縁を線で描くときの、線の縁の作り方の選び方。

use sake_geom::FillRule;
use sake_num::{Absent, OrAbsent as _};

use crate::Refusal;
use crate::cover::upright;
use crate::matrix::{IDENTITY, Matrix};
use crate::dashed::{Dashes, coursed, dashed};
use crate::figure::{Contour, Figure, Kind, Outline, ordered};
use crate::frame::{banded, hoop, paved, squared, tiles};
use crate::paint::{Canvas, Placed};
use crate::real::Real;
use crate::stroke::{Stroke, Transformed};
use crate::widen::{Look, widened};

impl Canvas {
    /// 尖った角の、太さ `width` の線で引いた長方形 `rect` の置き方。
    ///
    /// # 契約
    /// - 拒む: [`Canvas::shape`] の断る遠い長方形は `WideDrawing`
    /// - 後: 縦と横の向きの一つの長方形なら長方形を塗る置き方、画素ごとに塗る斜めの線は [`Canvas::tiled`] の置き方、他は並べた長方形の置き方。`winding` は塗り方 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub fn framed(&self, rect: [Real; 4], width: Real, rule: FillRule) -> Result<Vec<Placed>, Refusal> {
        let tiles = tiles(rect, width);
        match tiles.as_slice() {
            [tile] if upright(self.matrix) => self.place(*tile).map(Vec::from_iter),
            [_, _, ..] if !self.smooth && !upright(self.matrix) && self.near(&tiles) => Ok(self.tiled(&tiles)),
            _ => self.shape(&Figure::of(paved(tiles, rule))).map(Vec::from_iter),
        }
    }

    /// 図形 `figure` の縁を、太さ `width` と書式 `style` の線で引いた置き方。
    ///
    /// # 契約
    /// - 拒む: 遠過ぎる線は `WideDrawing`
    /// - 後: 線の縁の輪郭を塗る置き方。引かない旗の線では切る。有限でない数があるか、塗る画素が無ければ `None` @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub fn lined(&self, figure: &Figure, width: Real, style: Option<&Stroke>) -> Result<Vec<Placed>, Refusal> {
        match style.map(|style| style.transform).absent(Absent::Omitted, Transformed::Normal) {
            Transformed::Normal => self.scaled(figure, width, style),
            Transformed::Fixed => self.apart(figure, (self.world, self.scale), width, style),
            Transformed::Hairline => self.apart(figure, (self.matrix, IDENTITY), Real::ONE, style),
        }
    }

    /// `under` で移した図形 `figure` の縁を、線の太さが `over` だけを受けるように引いた置き方。
    ///
    /// # 契約
    /// - 拒む: [`Canvas::scaled`] の拒むもの
    /// - 後: 図形を先に `under` で移し、`over` の下で引いた線 @test(sake::guests d2dfixed::the_default_host_matches_windows)
    fn apart(&self, figure: &Figure, (under, over): (Matrix, Matrix), width: Real, style: Option<&Stroke>) -> Result<Vec<Placed>, Refusal> {
        let parts = figure.parts.iter().map(|(outline, stages)| {
            let stages = stages.iter().copied().chain(core::iter::once(under)).collect();
            (outline.clone(), stages)
        });
        let moved = Figure { parts: parts.collect(), rule: figure.rule };
        Canvas { matrix: over, ..*self }.scaled(&moved, width, style)
    }

    /// 図形 `figure` の縁を、`matrix` を図形と太さの両方に掛けて引いた置き方。
    ///
    /// # 契約
    /// - 拒む: 遠過ぎる線は `WideDrawing`
    /// - 後: 線の縁の輪郭を塗る置き方 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn scaled(&self, figure: &Figure, width: Real, style: Option<&Stroke>) -> Result<Vec<Placed>, Refusal> {
        if !width.is_finite() || !self.matrix.iter().all(|value| value.is_finite()) {
            return Ok(Vec::new());
        }
        let (look, dashes) = (style.map(Look::of).absent(Absent::Omitted, Look::PLAIN), style.and_then(Dashes::of));
        if let [(outline, stages)] = figure.parts.as_slice()
            && stages.is_empty()
            && dashes.is_none()
        {
            let edges = match outline.kind {
                Kind::Rectangle(rect) if !rect.iter().all(|value| value.is_finite()) => return Ok(Vec::new()),
                Kind::Rectangle(rect) if squared(look.join) => return self.framed(rect, width, FillRule::Alternate),
                Kind::Rectangle(rect) => Some(banded(rect, width, look.join)),
                Kind::Round(rect, [across, down]) if across.equals(down) => Some(hoop(ordered(rect), across, width)),
                Kind::Round(..) | Kind::Path | Kind::Segment => None,
            };
            if let Some(contours) = edges {
                let edges = Outline { contours, ..Outline::empty() }.through(self.matrix);
                return if edges.finite() { self.traced(edges.contours, FillRule::Alternate).map(Vec::from_iter) } else { Ok(Vec::new()) };
            }
        }
        let mut contours: Vec<Contour> = Vec::new();
        for (outline, stages) in &figure.parts {
            let (outline, course) = coursed(outline, stages);
            if !outline.finite() {
                return Ok(Vec::new());
            }
            let edges = match &dashes {
                Some(dashes) if !dashes.solid(course) => dashed((&outline, course), self.matrix, width, (look, dashes))?,
                _ => widened(&outline, self.matrix, width, look)?,
            };
            contours.extend(edges);
        }
        self.traced(contours, FillRule::Winding).map(Vec::from_iter)
    }
}

#[cfg(test)]
mod tests;
