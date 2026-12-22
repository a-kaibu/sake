//! 線の描画: 描く先の中へ切り、長い向きに値を補間する。光らせる画素は [`super::line`] が選ぶ。
//!
//! 節: D3D9.DRAW.LINES・LINECLIP、D3D8.LINE.VALUES (値は、切って 1/256 画素へ置いた両端の間で、長い向きだけに補間する)、D3D8.LINE.NEAR (遠近の値は同次の
//! 座標の逆数を掛けて補間し、画素で戻す)、D3D8.LINE.FOOT (足跡は長い向きの 2 画素の差だけ)。

use super::clip::{Corner, SIDES, Side, along, between, shifted};
use super::color::Rgba;
use super::cover::{places, snap};
use super::draw::Brush;
use super::line::Line;
use super::pixel::Target;
use super::plane::{Near, Run, paired};
use super::vertex::{Values, Vertex, View};
use crate::win::geom::Point;

/// 切った線。
#[derive(Clone, Copy, Debug)]
pub(super) struct Segment {
    /// 両端の 1/256 画素の位置。
    pub(super) ends: [Point<i32>; 2],
    /// 両端の値。
    pub(super) values: [Values; 2],
    /// 遠近の値の戻し方。
    pub(super) near: Near,
}

/// 切り取りの空間の線 `ends` を辺 `side` で切った両端。
///
/// # 契約
/// - 拒む: 両端が辺の外なら `None`
/// - 後: 外の端は、辺の上の点を `made` に通した端になる @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn([Corner<[f32; _]>; _], Side, F) -> Option<[Corner<[f32; _]>; _]>)]
fn trimmed<F: Fn(Corner<[f32; 4]>) -> Corner<[f32; 4]>>([a, b]: [Corner<[f32; 4]>; 2], side: Side, made: F) -> Option<[Corner<[f32; 4]>; 2]> {
    let (here, there) = (side.beyond(a.place), side.beyond(b.place));
    let at = || made(between(&a, &b, here / (here - there)));
    match (here < 0.0, there < 0.0) {
        (true, true) => None,
        (true, false) => Some([at(), b]),
        (false, true) => Some([a, at()]),
        (false, false) => Some([a, b]),
    }
}

/// 線 `a` から `b` の、大きさ `size` の描く先の中の部分の、両端の割合。
///
/// # 契約
/// - 拒む: 両端が同じ辺の外にあるか、描く先に掛からなければ `None`
/// - 後: 外に端のある辺だけを、画素の端で切った割合 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn([f32; _], [f32; _], [f32; _]) -> Option<[f32; _]>)]
fn inside([ax, ay]: [f32; 2], [bx, by]: [f32; 2], [width, height]: [f32; 2]) -> Option<[f32; 2]> {
    let (mut start, mut end) = (0.0f32, 1.0f32);
    for (one, two, size) in [(ax, bx, width), (ay, by, height)] {
        let at = |edge: f32| (edge - one) / (two - one);
        match (one < 0.0, two < 0.0) {
            (true, true) => return None,
            (true, false) => start = start.max(at(-0.5)),
            (false, true) => end = end.min(at(-0.5)),
            (false, false) => {}
        }
        match (one > size, two > size) {
            (true, true) => return None,
            (true, false) => start = start.max(at(size - 0.5)),
            (false, true) => end = end.min(at(size - 0.5)),
            (false, false) => {}
        }
    }
    (start <= end).then_some([start, end])
}

/// 切り取りの空間の線 `ends` の、画面 `view` の中の部分の両端と、それぞれが [`shifted`] の位置か。
///
/// # 契約
/// - 拒む: 両端が同じ辺の外にあれば `None`
/// - 後: 手前と奥の面 (作った端の色は 8 ビットへ丸める)、外に端のある辺の順に切った線。切った線の両端と、前に切った線の頂点 (`cuts`) の横と縦は、同次の座標の外へ出ない @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn([Corner<[f32; _]>; _], [bool; _], &View, &[Side]) -> Option<[(Corner<[f32; _]>, bool); _]>)]
fn in_space(mut ends: [Corner<[f32; 4]>; 2], cuts: [bool; 2], view: &View, bounds: &[Side]) -> Option<[(Corner<[f32; 4]>, bool); 2]> {
    for side in bounds {
        ends = trimmed(ends, *side, |made| Corner { values: made.values.rounded(), ..made })?;
    }
    let outside = SIDES.map(|side| ends.map(|end| side.beyond(end.place) < 0.0));
    if outside.contains(&[true; 2]) {
        return None;
    }
    if outside == [[false; 2]; 4] {
        let ([a, b], [one, two]) = (ends, cuts);
        return Some([(a, one), (b, two)].map(|(end, is_cut)| if is_cut { (shifted(end, view).held(), true) } else { (end, false) }));
    }
    ends = ends.map(|end| shifted(end, view));
    for (side, outside) in SIDES.into_iter().zip(outside) {
        if outside != [false; 2] {
            ends = trimmed(ends, side, |made| made)?;
        }
    }
    Some(ends.map(|end| (end.held(), true)))
}

impl Segment {
    /// 変換する頂点の、切り取りの空間の線 `ends`。
    ///
    /// # 契約
    /// - 拒む: 画面 `view` の外なら `None`
    /// - 後: 切った線の両端 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn([Corner<[f32; _]>; _], [bool; _], &View, &[Side]) -> Option<Self>)]
    fn spatial(ends: [Corner<[f32; 4]>; 2], cuts: [bool; 2], view: &View, bounds: &[Side]) -> Option<Self> {
        let [(from, one), (to, two)] = in_space(ends, cuts, view, bounds)?.map(|(Corner { place, values, .. }, moved)| {
            let shift = if moved { -0.5 } else { 0.0 };
            let [_, _, z, w] = place;
            let rhw = 1.0 / w;
            (snap(view.screen(place, rhw, shift)), values.set_at(view.depth(z, rhw), rhw).weighed(rhw))
        });
        Some(Segment { ends: [from, to], values: [one, two], near: Near::Scaled })
    }

    /// 変換した頂点 `a` から `b` への線。
    ///
    /// # 契約
    /// - 拒む: 画面 `view` の外か、長さが無ければ `None`
    /// - 後: 切った線の両端。切った線の端と、前に切った線の頂点は、右と下の画素の端で止まる @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Vertex, &Vertex, &View) -> Option<Self>)]
    fn placed(a: &Vertex, b: &Vertex, view: &View) -> Option<Self> {
        let size = [view.width, view.height].map(f32::from);
        let ([width, height], [start, end]) = (size, [a, b].map(|vertex| places(snap(vertex.place))));
        if start == end {
            return None;
        }
        let ([ax, ay], [bx, by]) = (start, end);
        let near = if [a, b].iter().any(|vertex| vertex.values.rhw() != 1.0) { Near::Divided } else { Near::Even };
        let [one, two] = [a, b].map(|vertex| near.weighed(vertex.values));
        let is_cut = a.leaves(view) || b.leaves(view);
        let at = |t: f32, own: bool| {
            let (place, values) = if t == 0.0 {
                (start, one)
            } else if t == 1.0 {
                (end, two)
            } else {
                ([along(ax, bx, t), along(ay, by, t)], one.joined(&two, |one, two| along(one, two, t)))
            };
            let [x, y] = place;
            (snap(if own { [x.min(width - 0.5), y.min(height - 0.5)] } else { place }), values)
        };
        let [first, last] = inside(start, end, size)?;
        let ((from, one), (to, two)) = (at(first, is_cut || a.cut), at(last, is_cut || b.cut));
        Some(Segment { ends: [from, to], values: [one, two], near })
    }
}

impl Brush<'_> {
    /// 線を描く。
    ///
    /// # 契約
    /// - 後: 光らせる画素が、長い向きに補間した値の色。平らな塗りなら、切る前の始まりの色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    #[flux_rs::spec(fn(&Self, &mut Target, &Vertex, &Vertex, Option<[f32; _]>))]
    pub(super) fn line(&self, target: &mut Target<'_>, a: &Vertex, b: &Vertex, hue: Option<Rgba>) {
        let view = &self.pipeline.view;
        let made = match a.clip.zip(b.clip) {
            Some((from, to)) => Segment::spatial([Corner { place: from, values: a.values, edge: true }, Corner { place: to, values: b.values, edge: true }], [a.cut, b.cut], view, &self.bounds),
            None => Segment::placed(a, b, view),
        };
        eprintln!("DBG line {:?} {:?} {:?} {:?} {:?}", a.clip, b.clip, a.place, b.place, made.as_ref().map(|m| m.ends.map(places)));
        if let Some(segment) = made {
            self.stroke(target, segment, hue);
        }
    }

    /// 切った線 `segment` を描く。`hue` は平らな塗りの色。
    ///
    /// # 契約
    /// - 後: 光らせる画素が、長い向きに補間した値の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    #[flux_rs::spec(fn(&Self, &mut Target, Segment, Option<[f32; _]>))]
    pub(super) fn stroke(&self, target: &mut Target<'_>, Segment { ends: [from, to], values: [one, two], near }: Segment, hue: Option<Rgba>) {
        let Some(line) = Line::new(from, to) else { return };
        let tall = to.y.abs_diff(from.y) > to.x.abs_diff(from.x);
        let [start, end] = [from, to].map(|end| {
            let [x, y] = places(end);
            (if tall { y } else { x }) + 0.5
        });
        let scale = 1.0 / (end - start);
        let value = |center: f32| {
            near.whole(one.joined(&two, |one, two| {
                let slope = (two - one) * scale;
                (one - slope * start) + slope * center
            }))
        };
        let [left, top] = self.base;
        let [across, down] = self.window.clone();
        let [columns, rows] = line.reach(across.end, down.end);
        for row in rows.filter(|row| down.contains(row)) {
            for column in columns.clone().filter(|column| across.contains(column) && line.lights(*column, row)) {
                let (at, base) = if tall { (row, top) } else { (column, left) };
                let values = value(f32::from(at) + 0.5);
                let first = paired(at, base);
                let pair = [value(first), value(first + 1.0)];
                self.dot(target, [column, row], &Run { values: hue.map_or(values, |hue| values.colored(hue)), pair, tall });
            }
        }
    }
}
