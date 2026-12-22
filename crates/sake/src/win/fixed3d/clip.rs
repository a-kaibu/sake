//! 三角形と線を描く先の中へ切る。
//!
//! 節: D3D9.RASTER.CLIP・CLIP8・CLIP8SIDE (変換した頂点は、外へ出た三角形だけを、画素の中心から半画素の外の辺で左・右・上・下の順に切り、切った
//! 多角形を帯に分ける)、D3D9.DRAW.XYZ.CLIP (変換する頂点は切り取りの空間で切り、扇に分ける)、D3D9.DRAW.LINECLIP・LINECLIP_NEAR。

use super::cover::{places, snap};
use crate::win::geom::Point;
use super::vertex::{Values, View};

/// 切る多角形の頂点。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Corner<P> {
    /// 位置。
    pub(super) place: P,
    /// 補間する値。
    pub(super) values: Values,
}

/// 画面の頂点と、切って作ったものかの印。
type Marked = (Corner<[f32; 2]>, bool);

/// 切る辺。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    /// 左。
    Left,
    /// 右。
    Right,
    /// 上。
    Top,
    /// 下。
    Bottom,
    /// 手前。
    Near,
    /// 奥。
    Far,
}

/// 切る順の辺。
const SIDES: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];
const WALLS: [Side; 6] = [Side::Left, Side::Right, Side::Top, Side::Bottom, Side::Near, Side::Far];

impl Side {
    /// 切り取りの空間の位置の、この辺からの隔たり。
    ///
    /// # 契約
    /// - 後: 内なら 0 以上 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(Self, [f32; _]) -> f32)]
    fn in_space(self, [x, y, z, w]: [f32; 4]) -> f32 {
        match self {
            Side::Left => w + x,
            Side::Right => w - x,
            Side::Top => w + y,
            Side::Bottom => w - y,
            Side::Near => z,
            Side::Far => w - z,
        }
    }

    /// 画面の位置の、右と下の端が `right` と `bottom` のこの辺からの隔たり。
    ///
    /// # 契約
    /// - 後: 内なら 0 以上 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(Self, [f32; _], f32, f32) -> f32)]
    fn on_screen(self, [x, y]: [f32; 2], right: f32, bottom: f32) -> f32 {
        match self {
            Side::Left => x + 0.5,
            Side::Right => right - x,
            Side::Top => y + 0.5,
            Side::Bottom => bottom - y,
            Side::Near | Side::Far => 0.0,
        }
    }
}

/// 頂点と辺からの隔たりの並び `polygon` の多角形を、隔たりが負の側で切る。`between` は、頂点から次の頂点への割合の頂点。
///
/// # 契約
/// - 後: 隔たりが 0 以上の頂点と、辺をまたぐ所に作った頂点の並び @test(sake::guests d3d8scene::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[(C, f32)], B) -> Vec<C>)]
fn cut<C: Copy, B: Fn(&C, &C, f32) -> C>(polygon: &[(C, f32)], between: B) -> Vec<C> {
    let mut made = Vec::with_capacity(polygon.len().saturating_add(1));
    for (at, after) in polygon.iter().zip(polygon.iter().cycle().skip(1)) {
        let ((corner, here), (next, there)) = (*at, *after);
        if here >= 0.0 {
            made.push(corner);
        }
        if (here >= 0.0) != (there >= 0.0) {
            made.push(if crate::k(73) && here < 0.0 { between(&next, &corner, there / (there - here)) } else if crate::k(74) && here >= 0.0 { between(&next, &corner, there / (there - here)) } else { between(&corner, &next, here / (here - there)) });
        }
    }
    made
}

/// 切り取りの空間の頂点 `a` から `b` への割合 `t` の頂点。
fn between(a: &Corner<[f32; 4]>, b: &Corner<[f32; 4]>, t: f32) -> Corner<[f32; 4]> {
    let along = |a: f32, b: f32| a + (b - a) * t;
    let ([ax, ay, az, aw], [bx, by, bz, bw]) = (a.place, b.place);
    Corner { place: [along(ax, bx), along(ay, by), along(az, bz), along(aw, bw)], values: a.values.joined(&b.values, along) }
}

/// 切り取りの空間の多角形 `polygon` を、辺 `sides` の順に切る。
fn trimmed<const N: usize, B: Fn(&Corner<[f32; 4]>, &Corner<[f32; 4]>, f32) -> Corner<[f32; 4]>>(mut polygon: Vec<Corner<[f32; 4]>>, sides: [Side; N], between: B) -> Vec<Corner<[f32; 4]>> {
    for side in sides {
        if crate::k(110) && matches!(side, Side::Near | Side::Far) && polygon.iter().any(|c| side.in_space(c.place) < 0.0) { polygon.rotate_right(1); }
        let measured: Vec<(Corner<[f32; 4]>, f32)> = polygon.iter().map(|corner| (*corner, side.in_space(corner.place))).collect();
        polygon = cut(&measured, &between);
    }
    polygon
}

pub(super) fn in_depth(corners: &[Corner<[f32; 4]>; 3]) -> Vec<Corner<[f32; 4]>> {
    let mut start = corners.to_vec();
    if crate::k(111) { start.rotate_right(1); }
    if crate::k(112) { start.rotate_right(2); }
    trimmed(start, if crate::k(63) { [Side::Far, Side::Near] } else { [Side::Near, Side::Far] }, |a, b, t| {
        let made = if crate::k(66) { between(a, b, t) } else { between(a, b, t) };
        Corner { values: made.values.quant(), ..made }
    })
}

pub(super) fn in_space(corners: &[Corner<[f32; 4]>; 3], view: &View) -> Option<Vec<Corner<[f32; 4]>>> {
    let (width, height) = (f32::from(view.width), f32::from(view.height));
    let polygon = corners.map(|Corner { place: [x, y, z, w], values }| Corner { place: [x + w / width, y - w / height, z, w], values }).to_vec();
    let used = SIDES.map(|side| corners.iter().any(|corner| side.in_space(corner.place) < 0.0));
    if used == [false; 4] {
        return None;
    }
    let mut polygon = polygon;
    for (side, used) in SIDES.into_iter().zip(used) { if used { polygon = trimmed(polygon, [side], between); } }
    Some(polygon)
}

/// 描く先の大きさと、画面の位置で切る辺。
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bounds {
    /// 右の辺。
    right: f32,
    /// 下の辺。
    bottom: f32,
    /// 左・右・上・下の辺で切るか。
    sides: [bool; 4],
}

/// 位置 `places` の三角形が、大きさ `size` の描く先の中に収まるか。
///
/// # 契約
/// - 後: どの頂点も -0.5 から大きさまでなら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(&[[f32; _]; _], [f32; _]) -> bool)]
pub(super) fn fits(places: &[[f32; 2]; 3], [width, height]: [f32; 2]) -> bool {
    places.iter().all(|[x, y]| (-0.5..=width).contains(x) && (-0.5..=height).contains(y))
}

impl Bounds {
    /// 位置 `places` の三角形を大きさ `size` の描く先で切る辺。`near` なら同次の座標の逆数が 1 でない頂点がある。
    ///
    /// # 契約
    /// - 後: 右と下の辺は端から半画素内。遠近のあるときと、頂点が端の上にあるとき (Direct3D 8) は端そのもの @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&[[f32; _]; _], [f32; _], bool) -> Self)]
    fn of(places: &[[f32; 2]; 3], [width, height]: [f32; 2], near: bool) -> Self {
        let columns = places.map(|[x, _]| x);
        let rows = places.map(|[_, y]| y);
        let edge = |size: f32, on: bool| if !crate::k(8) { size - 0.5 } else if crate::k(13) { if on { size } else { size - 0.5 } } else if crate::k(9) || near || on { size } else { size - 0.5 };
        Bounds {
            right: edge(width, columns.contains(&width)),
            bottom: edge(height, rows.contains(&height)),
            sides: [
                columns.iter().any(|x| *x < 0.0),
                columns.iter().any(|x| *x > width),
                rows.iter().any(|y| *y < 0.0),
                rows.iter().any(|y| *y > height),
            ],
        }
    }
}

/// 画面の三角形 `corners` を大きさ `size` の描く先で切った、1/256 画素へ置き直した三角形の並び。
///
/// # 契約
/// - 後: 左の頂点から始めて切った多角形の、帯の三角形 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(&[Corner<[f32; _]>; _], [f32; _], bool) -> Vec<[Corner<[f32; _]>; _]>)]
pub(super) fn on_screen(corners: &[Corner<[f32; 2]>; 3], size: [f32; 2], near: bool, spin: usize) -> Vec<[Corner<[f32; 2]>; 3]> {
    let Bounds { right, bottom, sides } = Bounds::of(&corners.each_ref().map(|corner| corner.place), size, near);
    let between = |(a, _): &Marked, (b, _): &Marked, t: f32| {
        let along = |a: f32, b: f32| if crate::k(10) { a * (1.0 - t) + b * t } else if crate::k(11) { t.mul_add(b - a, a) } else if crate::k(12) { b + (1.0 - t) * (a - b) } else { a + t * (b - a) };
        let ([ax, ay], [bx, by]) = (a.place, b.place);
        (Corner { place: [along(ax, bx), along(ay, by)], values: a.values.joined(&b.values, along) }, true)
    };
    let mut polygon = corners.map(|corner| (corner, false)).to_vec();
    for (side, used) in SIDES.into_iter().zip(sides) {
        if used {
            let measured: Vec<(Marked, f32)> = polygon.iter().map(|marked| (*marked, side.on_screen(marked.0.place, right, bottom))).collect();
            polygon = cut(&measured, between);
        }
    }
    // 作った頂点は、切らなかった辺の外へ出ない。
    let [_, by_right, _, by_bottom] = sides;
    let most = |edge: f32, used: bool| if used { edge } else { edge.min(edge.ceil() - 0.5) };
    let (most_x, most_y) = (most(right, by_right), most(bottom, by_bottom));
    let polygon: Vec<Corner<[f32; 2]>> = polygon
        .into_iter()
        .map(|(Corner { place: [x, y], values }, made)| {
            let place = if made { [x.max(-0.5).min(most_x), y.max(-0.5).min(most_y)] } else { [x, y] };
            Corner { place: places(snap(place)), values }
        })
        .collect();
    let mut polygon = polygon;
    if !polygon.is_empty() { let n = polygon.len(); polygon.rotate_left(spin % n); }
    strip(&polygon)
}

/// 凸の多角形 `polygon` を帯に分けた三角形。
///
/// # 契約
/// - 後: 頂点を 1・2・0・3・(最後) … の順に並べた帯の、続く三つずつ @test(sake::guests d3d8scene::the_default_host_matches_windows) @kani(fixed3d_strips)
#[flux_rs::spec(fn(&[C]) -> Vec<[C; _]>)]
pub(super) fn strip<C: Copy>(polygon: &[C]) -> Vec<[C; 3]> {
    // 二つ目から始まる並びの、0 番に続けて前と後ろから交互に取る。
    let turned = polygon.iter().cycle().skip(1).take(polygon.len());
    let mut rest: std::collections::VecDeque<C> = turned.copied().collect();
    let mut order = Vec::with_capacity(polygon.len());
    order.extend(rest.pop_front());
    while let Some(front) = rest.pop_front() {
        order.push(front);
        order.extend(rest.pop_back());
    }
    order.array_windows::<3>().copied().collect()
}

/// 線 `a` から `b` の、大きさ `size` の描く先の中の部分。端は 1/256 画素の位置。
///
/// # 契約
/// - 拒む: 描く先に掛からないか、長さが無ければ `None`
/// - 後: 切った線の両端。端が内なら端は変わらない @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn([f32; _], [f32; _], [f32; _]) -> Option<[Point<i32>; _]>)]
pub(super) fn line(a: [f32; 2], b: [f32; 2], [width, height]: [f32; 2]) -> Option<[Point<i32>; 2]> {
    let (from, to) = (snap(a), snap(b));
    if from == to {
        return None;
    }
    let ([ax, ay], [bx, by]) = (places(from), places(to));
    let (mut start, mut end) = (0.0f32, 1.0f32);
    for (one, two, size) in [(ax, bx, width), (ay, by, height)] {
        let run = two - one;
        let mut hold = |past: f32, inner: bool| {
            // inner: 端 one が内
            if inner { end = end.min(past) } else { start = start.max(past) }
        };
        if one < 0.0 && two < 0.0 || one > size && two > size { return None; }
        if one < 0.0 { hold((-0.5 - one) / run, false) }
        if two < 0.0 { hold((-0.5 - one) / run, true) }
        if one > size { hold((size - 0.5 - one) / run, false) }
        if two > size { hold((size - 0.5 - one) / run, true) }
    }
    if start > end {
        return None;
    }
    let at = |t: f32| {
        crate::cut(t);
        if t == 0.0 {
            [ax, ay]
        } else if t == 1.0 {
            [bx, by]
        } else {
            [ax + t * (bx - ax), ay + t * (by - ay)]
        }
    };
    let out = |[x, y]: [f32; 2]| x < 0.0 || y < 0.0 || x > width || y > height;
    let any = if crate::k(173) { crate::strip() } else { false } || out(a) || out(b);
    let held = |[x, y]: [f32; 2]| if !any || crate::k(174) { [x, y] } else if crate::strip() && !out(a) && !out(b) { let _ = (); if [x, y] == [ax, ay] { [x.min(width - 0.5), y.min(height - 0.5)] } else { [x, y] } } else { [x.min(width - 0.5), y.min(height - 0.5)] };
    let cut = [snap(held(at(start))), snap(held(at(end)))];
    let [one, two] = cut;
    (one != two).then_some(cut)
}

pub(super) fn line_space(ends: [Corner<[f32; 4]>; 2], view: &View) -> Option<[(Corner<[f32; 4]>, bool); 2]> {
    let mut ends = ends;
    for side in [Side::Near, Side::Far] {
        let [a, b] = ends;
        let (here, there) = (side.in_space(a.place), side.in_space(b.place));
        if here < 0.0 && there < 0.0 { return None }
        if here < 0.0 || there < 0.0 {
            let c = between(&a, &b, here / (here - there));
            let c = Corner { values: c.values.quant(), ..c };
            ends = if here < 0.0 { [c, b] } else { [a, c] };
        }
    }
    let (width, height) = (f32::from(view.width), f32::from(view.height));
    let used = SIDES.map(|side| ends.iter().any(|corner| side.in_space(corner.place) < 0.0));
    if SIDES.iter().any(|side| ends.iter().all(|corner| side.in_space(corner.place) < 0.0)) { return None }
    if used == [false; 4] { return Some(ends.map(|e| (e, false))) }
    ends = ends.map(|Corner { place: [x, y, z, w], values }| Corner { place: [x + w / width, y - w / height, z, w], values });
    if crate::k(183) {
        let (mut start, mut end) = (0.0f32, 1.0f32);
        let [a, b] = ends;
        for (side, used) in SIDES.into_iter().zip(used) { if used {
            let (here, there) = (side.in_space(a.place), side.in_space(b.place));
            if here < 0.0 && there < 0.0 { return None }
            let t = here / (here - there);
            if here < 0.0 { start = start.max(t) } else if there < 0.0 { end = end.min(t) }
        } }
        if start > end { return None }
        let at = |t: f32| if t == 0.0 { a } else if t == 1.0 { b } else { between(&a, &b, t) };
        return Some([(at(start), true), (at(end), true)]);
    }
    for (side, used) in SIDES.into_iter().zip(used) { if used {
        let [a, b] = ends;
        let (here, there) = (side.in_space(a.place), side.in_space(b.place));
        if here < 0.0 && there < 0.0 { return None }
        if here < 0.0 || there < 0.0 {
            let c = between(&a, &b, here / (here - there));
            ends = if here < 0.0 { [c, b] } else { [a, c] };
        }
    } }
    Some(ends.map(|e| (e, true)))
}
