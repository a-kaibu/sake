//! 画素を塗る順と、切り抜きの積み方。色の出し方は [`Source`] が持つ。

use super::blend::{over, restored, scaled};
use super::cover::{Cover, Edges, bounds, raised, upright};
use super::image::{Area, Image, Pixel};
use super::matrix::Matrix;
use super::picture::Picture;
use super::ramp::Ramp;
use crate::win::cases::D2d1Case;
use crate::win::real::Real;

/// 切り抜きの縁を整数に直す前に収める、画素の座標の大きさ。一番大きい描画先の一辺より大きい。
const FAR: Real = Real::of(16_777_216.0);

/// 描く先と、描く決まり。
#[derive(Debug)]
pub(super) struct Canvas<'i> {
    /// 画素。
    pub(super) image: &'i mut Image,
    /// 積んだ切り抜きの全てに入る範囲。
    pub(super) area: Area,
    /// 1/96 インチの座標から画素への行列。
    pub(super) matrix: Matrix,
    /// 縁を滑らかにするか。
    pub(super) smooth: bool,
}

/// 塗る色。
#[derive(Debug)]
pub(super) enum Source<'i> {
    /// どこでも同じ色。
    Solid(Pixel),
    /// 線形グラデーション。
    Ramp(Ramp),
    /// ビットマップ。
    Picture(Picture<'i>),
}

impl Source<'_> {
    /// 画素 (`x`, `y`) の、透けを掛けた色。
    ///
    /// # 契約
    /// - 後: 種類ごとの色 @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self, u32, u32) -> [u8; 4])]
    fn at(&self, x: u32, y: u32) -> Pixel {
        match self {
            Source::Solid(color) => *color,
            Source::Ramp(ramp) => ramp.at(x, y),
            Source::Picture(picture) => picture.at(x, y),
        }
    }
}

/// 塗る長方形の、変換した後の置き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Placed {
    /// 画素の座標の長方形。
    bounds: Edges,
    /// 色を歩く始めの画素 (横、縦)。
    pub(super) origin: [u32; 2],
    /// 塗りうる画素の、右と下の端。
    pub(super) end: [u32; 2],
}

impl Canvas<'_> {
    /// 長方形 `rect` の置き方。
    ///
    /// # 契約
    /// - 拒む: 斜めの行列は `SkewedDrawing`、縁の積があふれる長方形は `WideDrawing`
    /// - 後: 塗る物があればその置き方。数が一つでも有限でないか、画素が無ければ `None` @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (有限でなければ `None`)
    #[flux_rs::spec(fn(&Self, [Real; 4]) -> Result<Option<Placed>, D2d1Case>)]
    pub(super) fn place(&self, rect: Edges) -> Result<Option<Placed>, D2d1Case> {
        if !rect.iter().chain(&self.matrix).all(|value| value.is_finite()) {
            return Ok(None);
        }
        if !upright(self.matrix) {
            return Err(D2d1Case::SkewedDrawing);
        }
        let bounds = bounds(self.matrix, rect);
        let [left, top, right, bottom] = bounds;
        if !(left.abs().larger(right.abs()) * top.abs().larger(bottom.abs())).is_finite() {
            return Err(D2d1Case::WideDrawing);
        }
        let Area { left: first, top: above, right: last, bottom: below } = Cover::new(bounds, self.smooth).area().intersect(self.area);
        if first >= last || above >= below {
            return Ok(None);
        }
        let start = |edge: Real, least: u32| {
            let edge = edge.larger(-FAR).smaller(FAR);
            (if self.smooth { edge.floored() } else { raised(edge - Real::HALF) }).max(0).cast_unsigned().max(least)
        };
        Ok(Some(Placed { bounds, origin: [start(left, self.area.left), start(top, self.area.top)], end: [last, below] }))
    }

    /// 置いた長方形 `placed` を `source` で塗る。
    ///
    /// # 契約
    /// - 後: 範囲の中の画素に、覆う割合を掛けた色を重ねる @test(sake::guests d2dpaint::the_default_host_matches_windows)
    /// - 変える: self
    pub(super) fn fill(&mut self, placed: &Placed, source: &Source<'_>) {
        let cover = Cover::new(placed.bounds, self.smooth);
        for (x, y) in cover.area().intersect(self.area).places() {
            let level = cover.level(x, y);
            if let Some(below) = self.image.color(x, y).filter(|_| level != 0) {
                self.image.paint(x, y, over(scaled(source.at(x, y), level), below));
            }
        }
    }

    /// 範囲の全てを `color` にする。
    ///
    /// # 契約
    /// - 後: 切り抜きの中の画素が `color` @test(sake::guests d2dpaint::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 色はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, [u8; 4]))]
    pub(super) fn clear(&mut self, color: Pixel) {
        for (x, y) in self.area.places() {
            self.image.paint(x, y, color);
        }
    }
}

/// 積んだ切り抜き。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Clip {
    /// 画素の座標の長方形。
    edges: Edges,
    /// 外側の切り抜きとも重なる、描ける範囲。
    area: Area,
    /// 滑らかな切り抜きなら、積んだときの範囲の画素。
    before: Option<Image>,
}

impl Clip {
    /// 長方形 `rect` の切り抜きを、画素 `canvas` に積むときの値。
    ///
    /// # 契約
    /// - 拒む: 有限でない縁は `WideDrawing`
    /// - 後: 変換した角を囲む長方形。滑らかでなければ真ん中が中にある画素、滑らかなら少しでも掛かる画素 (幅か高さが無ければ左上の角の掛かる一つ) に描ける @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&Canvas, [Real; 4]) -> Result<Clip, D2d1Case>)]
    pub(super) fn new(canvas: &Canvas<'_>, rect: Edges) -> Result<Clip, D2d1Case> {
        let edges = bounds(canvas.matrix, rect);
        if !edges.iter().all(|edge| edge.is_finite()) {
            return Err(D2d1Case::WideDrawing);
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
        let before = if canvas.smooth {
            let mut held = Image::new(area.sides(), canvas.image.format()).ok_or(D2d1Case::HugeImage)?;
            held.copy([0, 0], canvas.image, area);
            Some(held)
        } else {
            None
        };
        Ok(Clip { edges, area, before })
    }

    /// 描ける範囲。
    ///
    /// # 契約
    /// - 後: 外側の切り抜きとも重なる範囲
    pub(super) const fn area(&self) -> Area {
        self.area
    }

    /// 外したときに、縁の画素へ積む前の画素を混ぜる。`outer` はすぐ外側の切り抜き。
    ///
    /// # 契約
    /// - 後: 滑らかな切り抜きの、縁の掛かる画素だけが、外の割合だけ積む前の画素へ戻る。外側の滑らかな切り抜きと同じ縁は戻さない @test(sake::guests d2dpaint::the_default_host_matches_windows)
    /// - 変える: image
    #[flux_rs::spec(fn(&Self, &mut Image, Option<&Clip>))]
    pub(super) fn finish(&self, image: &mut Image, outer: Option<&Clip>) {
        let Some(before) = &self.before else { return };
        let [left, top, right, bottom] = self.edges;
        if !left.below(right) || !top.below(bottom) {
            return;
        }
        let outer = outer.filter(|outer| outer.before.is_some()).map(|outer| outer.edges);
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
    #[flux_rs::spec(fn(&Self, u32) -> [Option<Real>; 2])]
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
