//! 頂点シェーダーの答えから、塗る三角形 ([`Face`]) を作る。
//!
//! CI の Windows の描画装置 (Microsoft Basic Render Driver) の規則 (guest/d3d11draw.golden):
//! - 三角形の頂点は、面の上で一番左 (同じなら一番下) のものから数える。平面の元と、切った多角形を分ける扇の要は、この順の初めの頂点。
//! - 三角形は、同次の座標で範囲の端 (手前・奥・左・右・上・下) を越える頂点があるときだけ、越えた端で順に切る。切った点の値は、内の頂点から
//!   外の頂点へ向けて補間する。
//! - 頂点の位置は w で割って描く範囲へ写し、1/256 画素へ、半分は偶数へ丸める。画素の値の平面は丸めた位置から求める。
//! - 頂点の値は 1/w を掛けて平面にし、画素ごとに 1/w の平面で割る。

use crate::win::drawing::{Outline, Plane};
use crate::win::geom::edge;
use crate::win::single::{narrow, nearest_f32, trunc_i32};

/// 1 画素の分け方。
const GRID: i64 = 256;

/// 描く範囲 (D3D11_VIEWPORT)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::win) struct Viewport {
    /// 左上。
    pub(in crate::win) corner: [f32; 2],
    /// 幅と高さ。
    pub(in crate::win) size: [f32; 2],
    /// 手前と奥の深さ。
    pub(in crate::win) depths: [f32; 2],
}

/// 塗らない三角形の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Cull {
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
struct Point {
    /// 同次の座標の位置。
    position: [f32; 4],
    /// 端までの、内を正とする隔たり。
    depths: [f32; 6],
    /// 値。
    values: Vec<f32>,
}

impl Point {
    /// 頂点 `corner`。
    ///
    /// # 契約
    /// - 後: 手前・奥・左・右・上・下の順の隔たりを持つ @test(cut_faces_cover_the_same_pixels)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(&Corner) -> Self)]
    fn of(corner: &Corner<'_>) -> Self {
        let position @ [x, y, z, w] = corner.position;
        Point { position, depths: [z, w - z, w + x, w - x, w - y, w + y], values: corner.values.to_vec() }
    }

    /// 自らと、`side` 番の端の外の `outer` を結ぶ辺の、端の上の点。
    ///
    /// # 契約
    /// - 前: 自らは端の内か上、`outer` は端の外 @caller
    /// - 後: 座標・隔たり・値を同じ割合で補間した点 @test(cut_faces_cover_the_same_pixels)
    ///
    /// 篩型で絞らない: 番号はどの値でも (外は 0 の隔たり)
    #[flux_rs::spec(fn(&Self, &Self, usize) -> Self)]
    fn cut(&self, outer: &Self, side: usize) -> Self {
        let depth = |point: &Self| point.depths.get(side).copied().unwrap_or(0.0);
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
///
/// 篩型で絞らない: 番号はどの値でも (外は全て内)
#[flux_rs::spec(fn(&[Point], usize) -> Vec<Point>)]
fn within(points: &[Point], side: usize) -> Vec<Point> {
    let inside = |point: &Point| point.depths.get(side).is_none_or(|depth| *depth >= 0.0);
    let mut kept = Vec::new();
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
struct Spot {
    /// 画素の角を整数とする、丸めた位置 (1/[`GRID`] 画素)。
    grid: [f32; 2],
    /// w の逆数。
    inverse: f32,
    /// 深さ。
    depth: f32,
    /// w の逆数を掛けた値。
    values: Vec<f32>,
}

impl Spot {
    /// 点 `point` を範囲 `view` へ写したもの。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の位置と値 @test(sake::guests d3d11draw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(&Point, &Viewport) -> Self)]
    fn of(point: &Point, view: &Viewport) -> Self {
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
    #[flux_rs::spec(fn(&Self) -> [i64; _])]
    fn at(&self) -> [i64; 2] {
        self.grid.map(|at| i64::from(trunc_i32(at)).saturating_sub(GRID / 2))
    }
}

/// 塗る三角形。
#[derive(Clone, Debug)]
pub(super) struct Face {
    /// 覆う画素。
    pub(super) outline: Outline,
    /// w の逆数の平面。どの画素でも 1 なら `None`。
    pub(super) inverse: Option<Plane>,
    /// 深さの平面。
    pub(super) depth: Plane,
    /// 値の平面。
    pub(super) values: Vec<Plane>,
    /// 面の上で時計回りの三角形か。
    pub(super) clockwise: bool,
}

impl Face {
    /// `a` を平面の元とする三角形。
    ///
    /// # 契約
    /// - 拒む: 面積が無いか、向きが `cull` なら `None`
    /// - 後: 覆う画素と平面 @test(cut_faces_cover_the_same_pixels) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn([&Spot; _], Cull) -> Option<Self>)]
    fn new([a, b, c]: [&Spot; 3], cull: Cull) -> Option<Self> {
        let area = edge(a.at(), b.at(), c.at());
        let clockwise = area > 0;
        if area == 0 || cull == (if clockwise { Cull::Clockwise } else { Cull::Counter }) {
            return None;
        }
        let spots = if clockwise { [a, b, c] } else { [a, c, b] };
        let (places, twice) = (spots.map(|spot| spot.grid.map(|at| at / 256.0)), nearest_f32(area.saturating_abs()) / 65536.0);
        let plane = |values: [f32; 3]| Plane::new(places, twice, values);
        let flat = spots.iter().all(|spot| spot.inverse == 1.0);
        Some(Face {
            outline: Outline(spots.map(Spot::at)),
            inverse: (!flat).then(|| plane(spots.map(|spot| spot.inverse))),
            depth: plane(spots.map(|spot| spot.depth)),
            values: (0..a.values.len()).map(|at| plane(spots.map(|spot| spot.values.get(at).copied().unwrap_or(0.0)))).collect(),
            clockwise,
        })
    }
}

/// 面の上の `next` が `best` より先の頂点か。
///
/// # 契約
/// - 後: 左か、同じ左で下なら `true` @test(cut_faces_cover_the_same_pixels) @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (比べるだけ)
#[flux_rs::spec(fn([f32; _], [f32; _]) -> bool)]
fn leads([x, y]: [f32; 2], [left, bottom]: [f32; 2]) -> bool {
    x < left || (x == left && y > bottom)
}

/// 頂点 `corners` の三角形を、範囲 `view` で切って塗る三角形に分けたもの。`clips` は手前と奥でも切るか。
///
/// # 契約
/// - 後: 冒頭の規則の三角形。全ての頂点が同じ端の外か、位置が数でなければ無い @test(cut_faces_cover_the_same_pixels) @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn(&[Corner; _], &Viewport, Cull, bool) -> Vec<Face>)]
pub(super) fn faces(corners: &[Corner<'_>; 3], view: &Viewport, cull: Cull, clips: bool) -> Vec<Face> {
    let first = if clips { 0 } else { 2 };
    let mut points: Vec<Point> = corners.iter().map(Point::of).collect();
    if points.iter().flat_map(|point| point.depths).any(f32::is_nan) {
        return Vec::new();
    }
    let places: Vec<[f32; 2]> = points.iter().map(|point| Spot::of(point, view).grid).collect();
    let leftmost = places.iter().enumerate().reduce(|best, next| if leads(*next.1, *best.1) { next } else { best });
    points.rotate_left(leftmost.map_or(0, |(at, _)| at));
    for side in first..6 {
        let outside = |point: &&Point| point.depths.get(side).is_some_and(|depth| *depth < 0.0);
        match points.iter().filter(outside).count() {
            0 => {}
            count if count == points.len() => return Vec::new(),
            _ => points = within(&points, side),
        }
    }
    let mut spots = Vec::new();
    for point in &points {
        if point.position.last().is_some_and(|w| *w > 0.0) {
            spots.push(Spot::of(point, view));
        }
    }
    let Some((base, rest)) = spots.split_first() else { return Vec::new() };
    rest.windows(2).filter_map(|pair| if let [here, next] = pair { Face::new([base, here, next], cull) } else { None }).collect()
}

#[cfg(test)]
mod tests {
    use super::{Corner, Cull, Viewport, faces};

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
                for face in faces(&corners(scale), view, Cull::None, true) {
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
