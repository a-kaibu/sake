//! 画素を塗る順と、切り抜きの積み方。色の出し方は [`Source`] が持つ。

use sake_raster::geom::Size;
use sake_save::Save;
use super::blend::{laid, over, restored, scaled, softened};
use super::cover::{Cover, Edges, bounds, moved, raised, upright};
use super::figure::{Contour, Figure, GUARD, Kind, Outline};
use super::flat::Mark;
use super::image::{Area, Image, Pixel};
use super::matrix::Matrix;
use super::picture::Picture;
use super::ramp::Ramp;
use super::scan::{Mask, Sampling};
use super::tile::triangles;
use crate::Refusal;
use crate::real::Real;

#[cfg(test)]
mod tests;

/// 切り抜きの縁を整数に直す前に収める、画素の座標の大きさ。一番大きい描画先の一辺より大きい。
const FAR: Real = Real::of(16_777_216.0);

/// 描く決まり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Canvas {
    /// 描画先の幅と高さ。
    pub pixels: [u32; 2],
    /// 積んだ切り抜きの全てに入る範囲。
    pub area: Area,
    /// 1/96 インチの座標から画素への行列。
    pub matrix: Matrix,
    /// 縁を滑らかにするか。
    pub smooth: bool,
}

/// 塗る色。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Source {
    /// どこでも同じ色。
    #[save(1)]
    Solid(#[save(1)] Pixel),
    /// 線形グラデーション。
    #[save(2)]
    Ramp(#[save(1)] Ramp),
    /// ビットマップ。
    #[save(3)]
    Picture(#[save(1)] Picture),
}

impl Source {
    /// 画素 (`x`, `y`) の、透けを掛けた色。
    ///
    /// # 契約
    /// - 後: 種類ごとの色 @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    fn at(&self, x: u32, y: u32) -> Pixel {
        match self {
            Source::Solid(color) => *color,
            Source::Ramp(ramp) => ramp.at(x, y),
            Source::Picture(picture) => picture.at(x, y),
        }
    }
}

/// 塗る形。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Form {
    /// 縁が横と縦の向きの長方形。
    #[save(1)]
    Upright(#[save(1)] Cover),
    /// 画素ごとの、覆う割合の表。
    #[save(2)]
    Shape(#[save(1)] Mask),
}

/// 塗る形の、変換した後の置き方。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Placed {
    /// 形。
    #[save(1)]
    form: Form,
    /// 色を歩く始めの画素 (横、縦)。
    #[save(2)]
    pub origin: [u32; 2],
    /// 塗りうる画素の、右と下の端。
    #[save(3)]
    pub end: [u32; 2],
    /// 切り抜きの全てに入る範囲。
    #[save(4)]
    area: Area,
}

impl Canvas {
    /// 長方形 `rect` の置き方。
    ///
    /// # 契約
    /// - 拒む: 縁の積があふれる長方形と、[`Canvas::shape`] の断る遠い長方形は `WideDrawing`
    /// - 後: 塗る物があればその置き方で、斜めの行列なら図形の置き方。数が一つでも有限でないか、画素が無ければ `None` @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (有限でなければ `None`)
    pub fn place(&self, rect: Edges) -> Result<Option<Placed>, Refusal> {
        if !rect.iter().chain(&self.matrix).all(|value| value.is_finite()) {
            return Ok(None);
        }
        if !upright(self.matrix) {
            return self.shape(&Figure::of(Outline::rectangle(rect)));
        }
        let bounds = bounds(self.matrix, rect);
        let [left, top, right, bottom] = bounds;
        if !(left.abs().larger(right.abs()) * top.abs().larger(bottom.abs())).is_finite() {
            return Err(Refusal::WideDrawing);
        }
        let cover = Cover::new(bounds, self.smooth);
        let Area { left: first, top: above, right: last, bottom: below } = cover.area().intersect(self.area);
        if first >= last || above >= below {
            return Ok(None);
        }
        let start = |edge: Real, least: u32| {
            let edge = edge.larger(-FAR).smaller(FAR);
            (if self.smooth { edge.floored() } else { raised(edge - Real::HALF) }).max(0).cast_unsigned().max(least)
        };
        Ok(Some(Placed { form: Form::Upright(cover), origin: [start(left, self.area.left), start(top, self.area.top)], end: [last, below], area: self.area }))
    }

    /// 図形 `figure` の置き方。
    ///
    /// # 契約
    /// - 拒む: [`Figure::polygons`] の断る遠い図形は `WideDrawing`
    /// - 後: 画素を覆う割合の表。塗る画素が無ければ `None` @test(sake::guests d2dshape::the_default_host_matches_windows) @test(sake::guests d2dgeom::the_default_host_matches_windows)
    pub fn shape(&self, figure: &Figure) -> Result<Option<Placed>, Refusal> {
        if let [part] = figure.parts.as_slice()
            && let Kind::Rectangle(rect) = part.0.kind
            && part.1.is_empty()
            && upright(self.matrix)
        {
            return self.place(rect);
        }
        Ok(self.masked(&figure.polygons(self.matrix, self.smooth, self.pixels)?, figure.winding, self.sampling()))
    }

    /// 塗る先の画素の座標にある、重なってよい長方形の並び `tiles` を合わせた形の置き方。
    ///
    /// # 契約
    /// - 拒む: [`Figure::polygons`] の断る遠い長方形は `WideDrawing`
    /// - 後: どれかの長方形に入る画素を一度だけ塗る置き方。塗る画素が無ければ `None` @test(sake::guests d2dtext::the_default_host_matches_windows)
    pub fn stamped(&self, tiles: &[Edges]) -> Result<Option<Placed>, Refusal> {
        let identity = [Real::ONE, Real::ZERO, Real::ZERO, Real::ONE, Real::ZERO, Real::ZERO];
        let polygons = Figure::of(Outline::rectangles(tiles)).polygons(identity, false, self.pixels)?;
        Ok(self.masked(&polygons, true, Sampling::Whole))
    }

    /// 塗る先の画素の座標にある、線の縁の輪郭 `contours` の置き方。
    ///
    /// # 契約
    /// - 拒む: [`Figure::traced`] の断る遠い輪郭は `WideDrawing`
    /// - 後: 画素を覆う割合の表。塗る画素が無ければ `None` @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub fn traced(&self, contours: Vec<Contour>, winding: bool) -> Result<Option<Placed>, Refusal> {
        Ok(self.masked(&Figure::traced(contours, self.smooth, self.pixels)?, winding, self.sampling()))
    }

    /// 長方形の並び `tiles` の角が、行列で移した後で [`GUARD`] の中にあるか。
    ///
    /// # 契約
    /// - 後: 外の角が無ければ `true` @test(sake::guests d2dedge::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[must_use]
    pub fn near(&self, tiles: &[Edges]) -> bool {
        tiles.iter().all(|[left, top, right, bottom]| {
            [[left, top], [right, top], [right, bottom], [left, bottom]].iter().flat_map(|corner| moved(self.matrix, corner.map(|at| *at))).all(|at| at.abs().at_most(GUARD))
        })
    }

    /// 斜めの長方形の並び `tiles` を滑らかにせずに塗る、三角形ごとの置き方。
    ///
    /// # 契約
    /// - 後: 塗る順の、画素のある三角形の置き方 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[must_use]
    pub fn tiled(&self, tiles: &[Edges]) -> Vec<Placed> {
        triangles(tiles, self.matrix, self.pixels).into_iter().filter_map(|triangle| self.masked(&[triangle], true, Sampling::Fine)).collect()
    }

    /// 図形の点の取り方。
    const fn sampling(&self) -> Sampling {
        if self.smooth { Sampling::Smooth } else { Sampling::Whole }
    }

    /// 格子に置いた多角形 `polygons` の置き方。`winding` は塗り方、`sampling` は点の取り方。
    ///
    /// # 契約
    /// - 拒む: 塗る画素が無ければ `None`
    /// - 後: 画素を覆う割合の表 @test(sake::guests d2dshape::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    fn masked(&self, polygons: &[Vec<Mark>], winding: bool, sampling: Sampling) -> Option<Placed> {
        let area = super::scan::reach(polygons, sampling)?.intersect(self.area);
        let Size { width, height } = area.sides();
        if width == 0 || height == 0 {
            return None;
        }
        let mask = Mask::new(polygons, winding, sampling, area);
        Some(Placed { form: Form::Shape(mask), origin: [area.left, area.top], end: [area.right, area.bottom], area })
    }
}

impl Placed {
    /// 縁が横と縦の向きの長方形か。
    ///
    /// # 契約
    /// - 後: [`Canvas::place`] の置き方なら `true` @test(sake::guests d2dshape::the_default_host_matches_windows)
    #[must_use]
    pub const fn upright(&self) -> bool {
        matches!(self.form, Form::Upright(..))
    }

    /// 画素 (`x`, `y`) を覆う割合 (255 で全て)。
    ///
    /// # 契約
    /// - 後: 形の割合。形の外は 0 @test(sake::guests d2dshape::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    fn level(&self, x: u32, y: u32) -> u8 {
        match &self.form {
            Form::Upright(cover) => cover.level(x, y),
            Form::Shape(mask) => mask.level(x, y),
        }
    }

    /// 置いた形を、`image` の画素に `source` で塗る。
    ///
    /// # 契約
    /// - 後: 範囲の中の画素に、覆う割合を掛けた色を重ねる。縁が横と縦の向きの長方形は最も近いバイト、他の図形は 256 で割る掛け方 @test(sake::guests d2dpaint::the_default_host_matches_windows)
    /// - 変える: image
    pub fn fill(&self, image: &mut Image, source: &Source) {
        let area = match &self.form {
            Form::Upright(cover) => cover.area(),
            Form::Shape(mask) => mask.area(),
        };
        for (x, y) in area.intersect(self.area).places() {
            let level = self.level(x, y);
            if let Some(below) = image.color(x, y).filter(|_| level != 0) {
                let color = source.at(x, y);
                image.paint(x, y, if self.upright() { over(scaled(color, level), below) } else { laid(softened(color, level), below) });
            }
        }
    }
}

/// `image` の範囲 `area` の全てを `color` にする。
///
/// # 契約
/// - 後: 範囲の中の画素が `color` @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 変える: image
///
/// 篩型で絞らない: 色はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Image, Area, [u8; 4]))]
pub fn wash(image: &mut Image, area: Area, color: Pixel) {
    for (x, y) in area.places() {
        image.paint(x, y, color);
    }
}

/// 積んだ切り抜き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Clip {
    /// 画素の座標の長方形。
    #[save(1)]
    edges: Edges,
    /// 外側の切り抜きとも重なる、描ける範囲。
    #[save(2)]
    area: Area,
    /// 縁が滑らかか。
    #[save(3)]
    smooth: bool,
}

impl Clip {
    /// 長方形 `rect` の切り抜きを、決まり `canvas` で積むときの値。
    ///
    /// # 契約
    /// - 拒む: 有限でない縁は `WideDrawing`
    /// - 後: 変換した角を囲む長方形。滑らかでなければ真ん中が中にある画素、滑らかなら少しでも掛かる画素 (幅か高さが無ければ左上の角の掛かる一つ) に描ける @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    pub fn new(canvas: &Canvas, rect: Edges) -> Result<Clip, Refusal> {
        let edges = bounds(canvas.matrix, rect);
        if !edges.iter().all(|edge| edge.is_finite()) {
            return Err(Refusal::WideDrawing);
        }
        let [left, top, right, bottom] = edges.map(|edge| edge.larger(-FAR).smaller(FAR));
        let [left, top, right, bottom] = if !canvas.smooth {
            [left, top, right, bottom].map(|edge| raised(edge - Real::HALF))
        } else if left.below(right) && top.below(bottom) {
            [left.floored(), top.floored(), raised(right), raised(bottom)]
        } else {
            [left.floored(), top.floored(), raised(left), raised(top)]
        };
        let [left, top, right, bottom] = [left, top, right, bottom].map(|edge| edge.max(0).cast_unsigned());
        let area = Area { left, top, right, bottom }.intersect(canvas.area);
        Ok(Clip { edges, area, smooth: canvas.smooth })
    }

    /// 描ける範囲。
    #[must_use]
    pub const fn area(&self) -> Area {
        self.area
    }

    /// 縁が滑らかか。
    #[must_use]
    pub const fn smooth(&self) -> bool {
        self.smooth
    }

    /// 外したときに、縁の画素へ積む前の画素 `before` ([`Clip::area`] の写し) を混ぜる。`outer` はすぐ外側の切り抜き。
    ///
    /// # 契約
    /// - 後: 滑らかな切り抜きの、縁の掛かる画素だけが、外の割合だけ積む前の画素へ戻る。外側の滑らかな切り抜きと同じ縁は戻さない @test(sake::guests d2dpaint::the_default_host_matches_windows)
    /// - 変える: image
    #[flux_rs::spec(fn(&Self, &mut Image, &Image, Option<&Clip>))]
    pub fn finish(&self, image: &mut Image, before: &Image, outer: Option<&Clip>) {
        let [left, top, right, bottom] = self.edges;
        if !left.below(right) || !top.below(bottom) {
            return;
        }
        let outer = outer.filter(|outer| outer.smooth).map(|outer| outer.edges);
        let shared = |pick: fn(Edges) -> Real| outer.is_some_and(|outer| pick(outer).equals(pick(self.edges)));
        let [width, height] = image.pixels().map(super::form::count);
        let across = Side { low: left.larger(Real::ZERO), high: right.smaller(width), low_shared: shared(|[left, _, _, _]| left), high_shared: shared(|[_, _, right, _]| right) };
        let down = Side { low: top.larger(Real::ZERO), high: bottom.smaller(height), low_shared: shared(|[_, top, _, _]| top), high_shared: shared(|[_, _, _, bottom]| bottom) };
        for (x, y) in self.area.places() {
            let Some(below) = before.color(x.wrapping_sub(self.area.left), y.wrapping_sub(self.area.top)) else { continue };
            for row in down.outside(y).into_iter().flatten() {
                for column in across.outside(x).into_iter().flatten() {
                    let outside = Real::ONE - (Real::ONE - column) * (Real::ONE - row);
                    if let Some(drawn) = image.color(x, y) {
                        image.paint(x, y, restored(drawn, below, outside));
                    }
                }
            }
        }
    }
}

/// 滑らかな切り抜きの、一方の向きの二つの縁。
#[derive(Clone, Copy, Debug)]
struct Side {
    /// 左か上の縁。
    low: Real,
    /// 右か下の縁。
    high: Real,
    /// 左か上の縁が、すぐ外側の切り抜きと同じか。
    low_shared: bool,
    /// 右か下の縁が、すぐ外側の切り抜きと同じか。
    high_shared: bool,
}

impl Side {
    /// 画素 `at` を通る縁ごとの、外の割合。
    ///
    /// # 契約
    /// - 後: 左か上の縁の外の割合と、右か下の縁の外の割合。どちらの縁も掛からない画素は 0 が一つ。外側と同じ縁は 0 @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    fn outside(&self, at: u32) -> [Option<Real>; 2] {
        let place = at.cast_signed();
        let (first, last) = (self.low.floored(), raised(self.high));
        let low = if place == first { self.low - Real::from_int(first) } else { Real::ZERO };
        let high = if place == last.wrapping_sub(1) { Real::from_int(last) - self.high } else { Real::ZERO };
        let kept = |share: Real, shared: bool| if shared { Real::ZERO } else { share };
        [
            (Real::ZERO.below(low) || high.is_zero()).then(|| kept(low, self.low_shared)),
            Real::ZERO.below(high).then(|| kept(high, self.high_shared)),
        ]
    }
}
