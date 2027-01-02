//! 頂点シェーダーの答えから、塗る三角形 ([`Face`]) を作る。
//!
//! CI の Windows の描画装置 (Microsoft Basic Render Driver) の規則 (guest/d3d11draw.golden):
//! - 三角形の頂点は、w で割る前の x が一番小さい (同じなら y が一番小さい) ものから数える。平面の元と、切った多角形を分ける扇の要は、この順の
//!   初めの頂点 (guest/d3d11depthbits.golden)。
//! - 三角形は、同次の座標で範囲の端 (手前・奥・左・右・上・下) を越える頂点があるときだけ、越えた端で順に切る。切った点の値は、内の頂点から
//!   外の頂点へ向けて補間する。
//! - 頂点の位置は w で割って描く範囲へ写し、1/256 画素へ、半分は偶数へ丸める。画素の値の平面は丸めた位置から求める。
//! - 頂点の値は 1/w を掛けて平面にし、画素ごとに 1/w の平面で割る。
//! - 深さの偏り ([`Bias`]) は、切った後の三角形ごとに深さの平面へ足す。
//! - 辺だけの塗り方は [`super::wire`] が辺ごとの線にする。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use smallvec::SmallVec;
use crate::drawing::{Outline, Plane};
use crate::geom::edge;
use super::bias::Bias;
use super::math;
use super::wire::{self, Cover};
pub use super::wire::{FillMode, Shape};
use crate::single::{narrow, nearest_f32, trunc_i32};

/// 置き場を確保せずに持つ、頂点の値の数。
const VALUES: usize = 16;

/// 三角形を 6 つの端で切った多角形の頂点の数の上限。
const CORNERS: usize = 9;

/// 頂点の値。
pub(super) type Values = SmallVec<[f32; VALUES]>;

/// 一つの三角形から作る、塗る三角形の列。
pub(super) type Faces = SmallVec<[Face; 2]>;

/// 切る多角形。
type Polygon = SmallVec<[Point; CORNERS]>;

/// 1 画素の分け方。
const GRID: i64 = 256;

/// 描く範囲 (D3D11_VIEWPORT)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Viewport {
    /// 左上。
    pub corner: [f32; 2],
    /// 幅と高さ。
    pub size: [f32; 2],
    /// 手前と奥の深さ。
    pub depths: [f32; 2],
}

/// 塗らない三角形の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Cull {
    /// 両方塗る。
    None,
    /// 面の上で時計回りの三角形。
    Clockwise,
    /// 面の上で反時計回りの三角形。
    Counter,
}

/// 頂点。
#[derive(Clone, Copy, Debug)]
pub(super) struct Corner<'a> {
    /// 同次の座標の位置。
    pub(super) position: [f32; 4],
    /// 画素シェーダーに渡す値。
    pub(super) values: &'a [f32],
}

/// 切る多角形の頂点。
#[derive(Clone, Debug)]
pub(super) struct Point {
    /// 同次の座標の位置。
    pub(super) position: [f32; 4],
    /// 端までの、内を正とする隔たり。
    pub(super) depths: [f32; 6],
    /// 値。
    pub(super) values: Values,
}

impl Point {
    /// 頂点 `corner`。
    ///
    /// # 契約
    /// - 後: 手前・奥・左・右・上・下の順の隔たりを持つ @test(cut_faces_cover_the_same_pixels)
    pub(super) fn of(corner: &Corner<'_>) -> Self {
        let position @ [x, y, z, w] = corner.position;
        Point { position, depths: [z, w - z, w + x, w - x, w - y, w + y], values: Values::from_slice(corner.values) }
    }

    /// 自らと、`side` 番の端の外の `outer` を結ぶ辺の、端の上の点。
    ///
    /// # 契約
    /// - 前: 自らは端の内か上、`outer` は端の外 @caller
    /// - 後: 座標・隔たり・値を同じ割合で補間した点 @test(cut_faces_cover_the_same_pixels)
    pub(super) fn cut(&self, outer: &Self, side: usize) -> Self {
        let depth = |point: &Self| point.depths.get(side).copied().absent(Absent::PastEnd, 0.0);
        let inside = depth(self);
        let (share, whole) = (f64::from(inside), f64::from(inside - depth(outer)));
        let between = |from: f32, to: f32| narrow(f64::from(from) + share * f64::from(to - from) / whole);
        let mut made = self.clone();
        for (made, to) in made.position.iter_mut().zip(outer.position) {
            *made = between(*made, to);
        }
        for (made, to) in made.depths.iter_mut().zip(outer.depths) {
            *made = between(*made, to);
        }
        for (made, to) in made.values.iter_mut().zip(&outer.values) {
            *made = between(*made, *to);
        }
        made
    }
}

/// 多角形 `points` の、`side` 番の端の内の部分。
///
/// # 契約
/// - 後: 内の頂点と、端を横切る辺の端の上の点を、元の順に並べた多角形 @test(cut_faces_cover_the_same_pixels)
fn within(points: &[Point], side: usize) -> Polygon {
    let inside = |point: &Point| point.depths.get(side).is_none_or(|depth| *depth >= 0.0);
    let mut kept = Polygon::new();
    for (here, next) in points.iter().zip(points.iter().cycle().skip(1)) {
        match (inside(here), inside(next)) {
            (true, true) => kept.push(here.clone()),
            (true, false) => kept.extend([here.clone(), here.cut(next, side)]),
            (false, true) => kept.push(next.cut(here, side)),
            (false, false) => {}
        }
    }
    kept
}

/// 描く範囲へ写した頂点。
#[derive(Clone, Debug)]
pub(super) struct Spot {
    /// 画素の角を整数とする、丸めた位置 (1/[`GRID`] 画素)。
    pub(super) grid: [f32; 2],
    /// w の逆数。
    pub(super) inverse: f32,
    /// 深さ。
    pub(super) depth: f32,
    /// w の逆数を掛けた値。
    pub(super) values: Values,
}

impl Spot {
    /// 点 `point` を範囲 `view` へ写したもの。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の位置と値 @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(super) fn of(point: &Point, view: &Viewport) -> Self {
        let [x, y, z, w] = point.position;
        let ([left, top], [width, height], [near, far]) = (view.corner, view.size, view.depths);
        let (across, down) = (width * 0.5, height * 0.5);
        let inverse = 1.0 / w;
        let place = [(x * inverse) * across + (left + across), (y * inverse) * -down + (top + down)];
        Spot {
            grid: place.map(|at| (at * 256.0).round_ties_even()),
            inverse,
            depth: (z * inverse) * (far - near) + near,
            values: point.values.iter().map(|value| value * inverse).collect(),
        }
    }

    /// 画素の中心を整数とする位置。
    ///
    /// # 契約
    /// - 後: 半画素ずらした整数の位置 @test(cut_faces_cover_the_same_pixels)
    pub(super) fn at(&self) -> [i64; 2] {
        self.grid.map(|at| i64::from(trunc_i32(at)).saturating_sub(GRID / 2))
    }
}

/// 塗る三角形。
#[derive(Clone, Debug)]
pub(super) struct Face {
    /// 覆う画素。
    pub(super) outline: Cover,
    /// w の逆数の平面。どの画素でも 1 なら `None`。
    pub(super) inverse: Option<Plane>,
    /// 深さの平面。
    pub(super) depth: Plane,
    /// 値の平面。
    pub(super) values: SmallVec<[Plane; VALUES / 2]>,
    /// 面の上で時計回りの三角形か。
    pub(super) clockwise: bool,
}

impl Face {
    /// `a` を平面の元とする三角形。
    ///
    /// # 契約
    /// - 拒む: 面積が無いか、向きが `cull` なら `None`
    /// - 後: 覆う画素と平面 @test(cut_faces_cover_the_same_pixels) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    fn new([a, b, c]: [&Spot; 3], cull: Cull, bias: &Bias) -> Option<Self> {
        let area = edge(a.at().into(), b.at().into(), c.at().into());
        let clockwise = area > 0;
        if area == 0 || cull == (if clockwise { Cull::Clockwise } else { Cull::Counter }) {
            return None;
        }
        let spots = if clockwise { [a, b, c] } else { [a, c, b] };
        let (places, twice) = (spots.map(|spot| spot.grid.map(|at| at / 256.0)), nearest_f32(area.saturating_abs()) / 65536.0);
        let plane = |values: [f32; 3]| Plane::new(places, twice, values);
        let flat = spots.iter().all(|spot| spot.inverse == 1.0);
        let mut depth = plane(spots.map(|spot| spot.depth));
        let amount = bias.amount(a.depth.max(b.depth).max(c.depth), depth.steps());
        // 偏りが無ければ平面に触れない。
        if amount != 0.0 {
            depth.lift(amount);
        }
        Some(Face {
            outline: Cover::Area(Outline(spots.map(Spot::at))),
            inverse: (!flat).then(|| plane(spots.map(|spot| spot.inverse))),
            depth,
            values: (0..a.values.len()).map(|at| plane(spots.map(|spot| math::real(spot.values.get(at).copied().absent(Absent::PastEnd, 0.0).to_bits())))).collect(),
            clockwise,
        })
    }
}

/// w で割る前の位置 `next` の頂点が `best` より先の頂点か。
///
/// # 契約
/// - 後: x が小さいか、同じ x で y が小さければ `true` @test(cut_faces_cover_the_same_pixels) @test(sake::guests d3d11depthbits::the_default_host_matches_windows)
fn leads([x, y, ..]: [f32; 4], [left, bottom, ..]: [f32; 4]) -> bool {
    x < left || (x == left && y < bottom)
}

/// 三角形の面の扱い。
#[derive(Clone, Copy, Debug)]
pub(super) struct Facing<'a> {
    /// 塗らない向き。
    pub(super) cull: Cull,
    /// 手前と奥の外を切るか。
    pub(super) clips: bool,
    /// 深さの偏り。
    pub(super) bias: &'a Bias,
    /// 塗り方。
    pub(super) fill: FillMode,
}

/// 頂点 `corners` の三角形を、範囲 `view` で切って塗る三角形に分けたもの。`facing` は面の扱いで、辺だけなら線に分ける。
///
/// # 契約
/// - 後: 冒頭の規則の三角形。全ての頂点が同じ端の外か、位置が数でなければ無い @test(cut_faces_cover_the_same_pixels) @test(sake::guests d3d11draw::the_default_host_matches_windows)
pub(super) fn faces(corners: &[Corner<'_>; 3], view: &Viewport, facing: Facing<'_>) -> Faces {
    let Facing { cull, clips, bias, fill } = facing;
    if fill == FillMode::Edges {
        return wire::edges(corners, view, cull, clips);
    }
    let first = if clips { 0 } else { 2 };
    let mut points: Polygon = corners.iter().map(Point::of).collect();
    if points.iter().flat_map(|point| point.depths).any(f32::is_nan) {
        return Faces::new();
    }
    let leftmost = points.iter().enumerate().reduce(|best, next| if leads(next.1.position, best.1.position) { next } else { best }).map(|(at, _)| at);
    points.rotate_left(leftmost.absent(Absent::Omitted, 0));
    for side in first..6 {
        let outside = |point: &&Point| point.depths.get(side).is_some_and(|depth| *depth < 0.0);
        match points.iter().filter(outside).count() {
            0 => {}
            count if count == points.len() => return Faces::new(),
            _ => points = within(&points, side),
        }
    }
    let mut spots: SmallVec<[Spot; CORNERS]> = SmallVec::new();
    for point in &points {
        if point.position.last().is_some_and(|w| *w > 0.0) {
            spots.push(Spot::of(point, view));
        }
    }
    let Some((base, rest)) = spots.split_first() else { return Faces::new() };
    rest.windows(2).filter_map(|pair| if let [here, next] = pair { Face::new([base, here, next], cull, bias) } else { None }).collect()
}

#[cfg(test)]
mod tests {
    use super::{Bias, Corner, Cull, Facing, FillMode, Viewport, faces};

    /// 切った三角形は、切らない大きな範囲の三角形の、範囲の中の画素をちょうど一度ずつ覆う。
    #[test]
    fn cut_faces_cover_the_same_pixels() {
        let small = Viewport { corner: [0.0; 2], size: [16.0; 2], depths: [0.0, 1.0] };
        // 中心の同じ、三倍の範囲。
        let large = Viewport { corner: [-16.0; 2], size: [48.0; 2], ..small };
        for seed in 0u8..200 {
            let place = |step: u8| f32::from(seed.wrapping_mul(step).wrapping_add(step) % 96) / 16.0 - 3.0;
            let positions = [[place(7), place(11)], [place(29), place(41)], [place(53), place(71)]].map(|[x, y]| [x.round() + 0.03, y.round() + 0.03, 0.5, 1.0]);
            let corners = |scale: f32| positions.map(|[x, y, z, w]| Corner { position: [x / scale, y / scale, z, w], values: &[] });
            let covered = |view: &Viewport, scale: f32, shift: i64| {
                let mut count = [[0u8; 16]; 16];
                for face in faces(&corners(scale), view, Facing { cull: Cull::None, clips: true, bias: &Bias::default(), fill: FillMode::Solid }) {
                    for (row, y) in count.iter_mut().zip(0..) {
                        let span = face.outline.span(y - shift, 48);
                        for (cell, x) in row.iter_mut().zip(0..) {
                            *cell += u8::from(span.contains(&(x - shift)));
                        }
                    }
                }
                count
            };
            let (cut, whole) = (covered(&small, 1.0, 0), covered(&large, 3.0, 0));
            assert!(cut.iter().flatten().all(|count| *count <= 1));
            let differing = cut.iter().flatten().zip(whole.iter().flatten()).filter(|(cut, whole)| cut != whole).count();
            // 切った点の丸めで変わるのは、辺の上の画素だけ。
            assert!(differing <= 4, "{seed}: {differing}");
        }
    }
}
