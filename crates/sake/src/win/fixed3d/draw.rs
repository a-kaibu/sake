//! 形の組み立てと、一回の描画。
//!
//! 節: D3D9.DRAW.ASSEMBLY (帯の奇数番目は後ろの二つを入れ替え、扇は一つ目の頂点を最後に置く)、D3D9.CULL、D3D9.RASTER.CLIP。

use super::clip::{self, Corner};
use super::color::{Rgba, color};
use super::cover::{Cover, places, point, snap};
use super::line::Line;
use super::pixel::{Output, Target};
use crate::win::geom::Point;
use super::plane::{Along, Even, Near, Places, Slopes};
use super::stage::{Chain, STAGES, Stage};
use super::vertex::{Layout, Placer, PointRule, PointSize, Space, Values, Vertex, View};

/// 描く形 (D3DPRIMITIVETYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Shape {
    /// 点。
    Points,
    /// 二つずつの線。
    Lines,
    /// 続く線。
    LineStrip,
    /// 三つずつの三角形。
    Triangles,
    /// 帯。
    Strip,
    /// 扇。
    Fan,
}

impl Shape {
    /// 番号 `code` (D3DPRIMITIVETYPE) の形。
    ///
    /// # 契約
    /// - 拒む: 1 から 6 でなければ `None`
    /// - 後: 番号の形 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    pub(in crate::win) const fn of(code: u32) -> Option<Self> {
        Some(match code {
            1 => Shape::Points,
            2 => Shape::Lines,
            3 => Shape::LineStrip,
            4 => Shape::Triangles,
            5 => Shape::Strip,
            6 => Shape::Fan,
            _ => return None,
        })
    }

    /// `count` 個の形の頂点の数。
    ///
    /// # 契約
    /// - 後: 形ごとの数。32 ビットに収まらなければ端 @kani(fixed3d_shapes)
    ///
    /// 篩型で絞らない: 数はどの値でも (収まらなければ端で止まる)
    #[flux_rs::spec(fn(Self, u32) -> u32)]
    pub(in crate::win) const fn vertices(self, count: u32) -> u32 {
        match self {
            Shape::Points => count,
            Shape::Lines => count.saturating_mul(2),
            Shape::LineStrip => count.saturating_add(1),
            Shape::Triangles => count.saturating_mul(3),
            Shape::Strip | Shape::Fan => count.saturating_add(2),
        }
    }
}

/// 描かない向き (D3DCULL)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Cull {
    /// 全て描く。
    Nothing,
    /// 時計回りを描かない。
    Clockwise,
    /// 反時計回りを描かない。
    Counterclockwise,
}

impl Cull {
    /// 番号 `code` (D3DCULL) の向き。
    ///
    /// # 契約
    /// - 後: 番号の向き。列挙に無い番号は、x86 の実行系では反時計回り (D3D9.CULL.BAD) @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (全ての語で定まる)
    #[flux_rs::spec(fn(u32) -> Self)]
    pub(in crate::win) const fn of(code: u32) -> Self {
        match code {
            1 => Cull::Nothing,
            2 => Cull::Clockwise,
            _ => Cull::Counterclockwise,
        }
    }

    /// 面積 `area` (画面で時計回りが正) の三角形を描くか。
    ///
    /// # 契約
    /// - 後: 面積が無いか、描かない向きなら偽 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 面積はどの値でも
    #[flux_rs::spec(fn(Self, f64) -> bool)]
    fn keeps(self, area: f64) -> bool {
        match self {
            Cull::Nothing => area != 0.0,
            Cull::Clockwise => area < 0.0,
            Cull::Counterclockwise => area > 0.0,
        }
    }
}

/// 描けない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Refusal {
    /// 頂点のバイトが足りない。
    Short,
    /// 遠近のある線は測っていない。
    NearLine,
    /// 手前か奥の面をまたぐ形は測っていない。
    DepthClip,
}

/// 一回の描画の状態。
#[derive(Clone, Debug)]
pub(in crate::win) struct Pipeline<'a> {
    /// テクスチャの段。
    pub(in crate::win) stages: [Stage<'a>; STAGES],
    /// D3DRS_TEXTUREFACTOR (D3DCOLOR)。
    pub(in crate::win) factor: u32,
    /// 平らな塗りか (D3DSHADE_FLAT)。
    pub(in crate::win) flat: bool,
    /// 描かない向き。
    pub(in crate::win) cull: Cull,
    /// ビューポート。
    pub(in crate::win) view: View,
    /// 変換する頂点の空間。
    pub(in crate::win) space: Space,
    /// 点の大きさの決め方。
    pub(in crate::win) points: PointRule,
    /// 画素の試験と書き込み。
    pub(in crate::win) output: Output,
}

/// 一回の描画の、画素へ描くもの。
struct Brush<'a> {
    /// 状態。
    pipeline: &'a Pipeline<'a>,
    /// 段の手順。
    chain: Chain<'a>,
    /// 頂点の位置の元の画素。変換した頂点ならビューポートの左上、変換する頂点なら描く先の左上。
    base: [u16; 2],
    /// 描く画素の、`base` からの横と縦の範囲 (ビューポートの中)。
    window: [std::ops::Range<u16>; 2],
}

impl Pipeline<'_> {
    /// 形 `layout` の頂点のバイト `vertices` を、番号の並び `order` の順に `shape` へ組んで描く。
    ///
    /// # 契約
    /// - 拒む: 頂点のバイトが足りないか、測っていない形なら何も描かず [`Refusal`]
    /// - 後: 描く先が、覆った画素だけ変わった @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&Self, &mut Target, Layout, Shape, (&[&[u8]], &[usize])) -> Result<(), Refusal>)]
    pub(in crate::win) fn draw(&self, target: &mut Target<'_>, layout: Layout, shape: Shape, (vertices, order): (&[&[u8]], &[usize])) -> Result<(), Refusal> {
        crate::TRI.store(0, std::sync::atomic::Ordering::Relaxed); if crate::k(1001) { eprintln!("D"); }
        let placer = Placer::new(layout, &self.space, self.view, self.points, &self.stages);
        let mut placed = Vec::with_capacity(vertices.len());
        for raw in vertices {
            placed.push(placer.vertex(raw).ok_or(Refusal::Short)?);
        }
        let mut used = Vec::with_capacity(order.len());
        for index in order {
            used.push(*placed.get(*index).ok_or(Refusal::Short)?);
        }
        if matches!(shape, Shape::Lines | Shape::LineStrip) && used.iter().any(|vertex| vertex.clip.is_some() || vertex.values.rhw() != 1.0) {
            if !crate::k(180) { return Err(Refusal::NearLine); }
        }
        if used.iter().filter_map(|vertex| vertex.clip).any(|[_, _, z, w]| z < 0.0 || z > w) {
            if !crate::k(61) { return Err(Refusal::DepthClip); }
        }
        let View { x, y, width, height, .. } = self.view;
        let (base, window) = if layout.is_placed() { ([x, y], [0..width, 0..height]) } else { ([0, 0], [x..x.saturating_add(width), y..y.saturating_add(height)]) };
        let brush = Brush { pipeline: self, chain: Chain::new(&self.stages, color(self.factor), layout.shines()), base, window };
        let mut done = vec![false; placed.len()];
        let mut draw3 = |target: &mut Target<'_>, at: [usize; 3]| {
            let corners = at.map(|i| placed[i]);
            let out = corners.iter().any(|v| match v.clip {
                Some([x, y, z, w]) => x < -w || x > w || y < -w || y > w || z < 0.0 || z > w,
                None => { let [x, y] = v.place; x < 0.0 || y < 0.0 || x > f32::from(width) || y > f32::from(height) }
            });
            brush.triangle(target, &corners, at.map(|i| done[i]));
            if out { for i in at { done[i] = true; } }
        };
        match shape {
            Shape::Points => {
                for vertex in &used {
                    brush.point(target, vertex);
                }
            }
            Shape::Lines => {
                crate::STRIP.store(false, std::sync::atomic::Ordering::Relaxed);
                for ends in used.as_chunks::<2>().0 {
                    brush.line(target, ends);
                }
            }
            Shape::LineStrip => {
let mut before = false;
                for ends in used.array_windows::<2>() {
                    crate::STRIP.store(before, std::sync::atomic::Ordering::Relaxed);
                    before = ends.iter().any(|v| { let [x, y] = v.place; x < 0.0 || y < 0.0 || x > f32::from(width) || y > f32::from(height) });
                    brush.line(target, ends);
                }
            }
            Shape::Triangles => {
                for corners in order.as_chunks::<3>().0 {
                    draw3(target, *corners);
                }
            }
            Shape::Strip => {
                for (corners, odd) in order.array_windows::<3>().zip([false, true].into_iter().cycle()) {
                    let [a, b, c] = *corners;
                    draw3(target, if odd { [a, c, b] } else { [a, b, c] });
                }
            }
            Shape::Fan => {
                if let Some((hub, rim)) = order.split_first() {
                    for [a, b] in rim.array_windows::<2>() {
                        draw3(target, [*a, *b, *hub]);
                    }
                }
            }
        }
        Ok(())
    }
}

impl Brush<'_> {
    /// 画素 `pixel` に値 `input` の色を描く。
    ///
    /// # 契約
    /// - 後: 描く先の画素が [`Output::draw`] の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    #[flux_rs::spec(fn(&Self, &mut Target, [u16; _], &V))]
    fn dot<V: super::stage::Varied>(&self, target: &mut Target<'_>, pixel: [u16; 2], input: &V) {
        let ([column, row], [left, top]) = (pixel, self.base);
        self.pipeline.output.draw(target, [column.saturating_add(left), row.saturating_add(top)], &self.chain, input);
    }

    /// 点を描く。
    ///
    /// # 契約
    /// - 後: 点の四角の中の画素が、頂点の値の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    #[flux_rs::spec(fn(&Self, &mut Target, &Vertex))]
    fn point(&self, target: &mut Target<'_>, vertex: &Vertex) {
        let [x, y] = vertex.place;
        let [across, down] = self.window.clone();
        let (columns, rows) = (point(x, vertex.size, across), point(y, vertex.size, down));
        for row in rows {
            for column in columns.clone() {
                let along = |pixel: u16, at: f32| (f32::from(pixel) - at) / vertex.size.drawn + 0.5;
                let values = if self.pipeline.points.sprite { vertex.values.spread_over([along(column, x), along(row, y)]) } else { vertex.values };
                self.dot(target, [column, row], &Even(values));
            }
        }
    }

    /// 変換した頂点の線を描く。
    ///
    /// # 契約
    /// - 後: 光らせる画素が、長い向きに補間した値の色。平らな塗りなら始まりの色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    #[flux_rs::spec(fn(&Self, &mut Target, &[Vertex; _]))]
    fn line(&self, target: &mut Target<'_>, ends: &[Vertex; 2]) {
        let hue = ends[0].values.diffuse();
        let near = ends.iter().any(|v| v.values.rhw() != 1.0);
        let [a, b] = ends;
        let (from, to, one, two, mode) = if let Some((ca, cb)) = a.clip.zip(b.clip) {
            let Some([p, q]) = clip::line_space([(a, ca), (b, cb)].map(|(v, place)| Corner { place, values: v.values }), &self.pipeline.view) else { return };
            let of = |c: Corner<[f32; 4]>, moved: bool| { let rhw = 1.0 / c.place[3]; let v = self.pipeline.view.screen(c.place, rhw, if moved { -0.5 } else { 0.0 }); (v, c.values.with_rhw(rhw).weighed(rhw)) };
            let ((p0, v0), (p1, v1)) = (of(p.0, p.1), of(q.0, q.1));
            (snap(p0), snap(p1), v0, v1, if crate::k(181) { Near::Divided } else { Near::Scaled })
        } else {
            let View { width, height, .. } = self.pipeline.view;
            let weigh = |v: &Vertex| if near { v.values.weighed(v.values.rhw()) } else { v.values };
            let (va, vb) = (weigh(a), weigh(b));
            let outside = |pick: fn([f32; 2]) -> f32, size: u16| {
                let ends = [a.place, b.place].map(pick);
                ends.iter().all(|end| *end < 0.0) || ends.iter().all(|end| *end > f32::from(size))
            };
            if outside(|[x, _]| x, width) || outside(|[_, y]| y, height) {
                return;
            }
            crate::clear();
            let Some([from, to]) = clip::line(a.place, b.place, [f32::from(width), f32::from(height)]) else { return };
            let ts = crate::cuts();
            let mix = |t: f32| if t == 0.0 { va } else if t == 1.0 { vb } else { va.joined(&vb, |one, two| one + (two - one) * t) };
            (from, to, mix(ts[0]), mix(ts[1]), if near { if crate::k(182) { Near::Scaled } else { Near::Divided } } else { Near::Even })
        };
        let Some(line) = Line::new(from, to) else { return };
        let tall = to.y.abs_diff(from.y) > to.x.abs_diff(from.x);
        let along = |[x, y]: [f32; 2]| if tall { y } else { x };
        let [start, end] = [from, to].map(|p| along(places(p)) + 0.5);
        let scale = 1.0 / (end - start);
        let [across, down] = self.window.clone();
        let [columns, rows] = line.reach(self.base[0].max(across.end), self.base[1].max(down.end));
        for row in rows.filter(|r| down.contains(r)) {
            for column in columns.clone().filter(|column| across.contains(column) && line.lights(*column, row)) {
                let at = if tall { row } else { column };
                let made = |at: u16| {
                    let v = one.joined(&two, |one, two| {
                        let slope = (two - one) * scale;
                        (one - slope * start) + slope * (f32::from(at) + 0.5)
                    });
                    match mode { Near::Even => v, Near::Scaled => v.weighed(1.0 / v.rhw()), Near::Divided => v.shared(v.rhw()) }
                };
                let whole = made(at);
                let left = at & !1;
                let quad = [made(left), made(left + 1)];
                self.dot(target, [column, row], &Along { values: if self.pipeline.flat { whole.colored(hue) } else { whole }, quad, tall });
            }
        }
    }

    /// 三角形を描く。
    ///
    /// # 契約
    /// - 後: 覆う画素が、補間した値の色。平らな塗りなら一つ目の頂点の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    #[flux_rs::spec(fn(&Self, &mut Target, &[Vertex; _]))]
    fn triangle(&self, target: &mut Target<'_>, corners: &[Vertex; 3], seen: [bool; 3]) {
        if !self.pipeline.cull.keeps(area(corners)) {
            return;
        }
        let [first, _, _] = corners;
        let flat = self.pipeline.flat.then(|| first.values.diffuse());
        let [a, b, c] = corners.map(|vertex| vertex.clip);
        match a.zip(b).zip(c) {
            Some(((a, b), c)) => self.spatial(target, corners, [a, b, c], flat, seen),
            None => self.placed(target, corners, flat, seen),
        }
    }

    /// 変換する頂点の三角形を描く。`clips` は切り取りの空間の位置。
    fn spatial(&self, target: &mut Target<'_>, corners: &[Vertex; 3], clips: [[f32; 4]; 3], flat: Option<Rgba>, seen: [bool; 3]) {
        if crate::k(1000) { for v in corners.iter() { eprintln!("O {} {} {} {:?}", v.place[0], v.place[1], v.values.rhw(), v.values.colour()); } }
        let deep = clips.iter().any(|[_, _, z, w]| *z < 0.0 || z > w);
        if !deep {
            self.sided(target, corners, clips, flat, seen);
            return;
        }
        let [a, b, c] = corners;
        let [ca, cb, cc] = clips;
        let polygon = clip::in_depth(&[(a, ca), (b, cb), (c, cc)].map(|(corner, place)| Corner { place, values: corner.values }));
        let mut m: Vec<(Vertex, [f32; 4])> = polygon.into_iter().map(|Corner { place: [x, y, z, w], values }| {
            let rhw = 1.0 / w;
            let place = [x, y, z, w];
            (Vertex { place: self.pipeline.view.screen(place, rhw, 0.0), values: values.with_rhw(rhw), clip: Some(place), size: PointSize { raw: 1.0, drawn: 1.0 } }, place)
        }).collect();
        for s in 0..6 { if crate::k(80 + s) && !m.is_empty() { let n = m.len(); m.rotate_left(s as usize % n); } }
        let pieces: Vec<[(Vertex, [f32; 4]); 3]> = if crate::k(90) { clip::strip(&m) } else if m.is_empty() { vec![] } else { m[1..].windows(2).map(|w| [m[0], w[0], w[1]]).collect() };
        for piece in pieces {
            self.sided(target, &piece.map(|p| p.0), piece.map(|p| p.1), flat, [false; 3]);
        }
    }

    fn sided(&self, target: &mut Target<'_>, corners: &[Vertex; 3], clips: [[f32; 4]; 3], flat: Option<Rgba>, seen: [bool; 3]) {
        let [a, b, c] = corners;
        let [ca, cb, cc] = clips;
        let mut m = [(a, ca), (b, cb), (c, cc)];
        if crate::k(303) || crate::k(304) {
            let View { width, height, .. } = self.pipeline.view;
            let (w, h) = (f32::from(width), f32::from(height));
            let key = |i: usize| -> f32 { let (v, c) = &m[i]; let [x, y] = v.place; let _ = (y, w, h); if !seen[i] { x } else if crate::k(304) { c[0] } else { c[0] / c[3] } };
            let (x, y, z) = (key(0), key(1), key(2));
            if y < x && y <= z { m.rotate_left(1) } else if z < x && z < y { m.rotate_left(2) }
        } else if crate::k(300) || crate::k(301) || crate::k(302) {
            let key = |i: usize| -> f32 { let (v, c) = &m[i]; if crate::k(300) { c[0] } else if crate::k(301) { v.place[0] } else { snap(v.place).x as f32 } };
            let (x, y, z) = (key(0), key(1), key(2));
            if y < x && y <= z { m.rotate_left(1) } else if z < x && z < y { m.rotate_left(2) }
        }
        let polygon = m.map(|(corner, place)| Corner { place, values: corner.values });
        let Some(polygon) = clip::in_space(&polygon, &self.pipeline.view) else {
            self.perspective(target, corners, flat);
            return;
        };
        let view = self.pipeline.view;
        let (width, height) = (f32::from(view.width), f32::from(view.height));
        let made: Vec<Vertex> = polygon
            .into_iter()
            .map(|Corner { place: [x, y, z, w], values }| {
                let rhw = 1.0 / w;
                Vertex { place: view.screen([x, y, z, w], rhw, -0.5), values: values.with_rhw(rhw), clip: Some([x - w / width, y + w / height, z, w]), size: PointSize { raw: 1.0, drawn: 1.0 } }
            })
            .collect();
        let n = made.len(); if n < 3 { return }
        let mut made = made;
        if let Some(r) = crate::turn_of() { made.rotate_left(r % n); }
        if crate::k(1001) { eprintln!("G {} {}", n, made.iter().map(|v| { let p = v.place; let o = corners.iter().position(|c| (c.values.rhw() - v.values.rhw()).abs() < 1e-7 && (c.place[0] - p[0]).abs() < 0.01 && (c.place[1] - p[1]).abs() < 0.01).map_or("-".to_string(), |i| i.to_string()); format!("{o}:{:.3}:{:.3}:{:.4}", p[0], p[1], v.values.rhw()) }).collect::<Vec<_>>().join(" ")); eprintln!("GO {}", corners.iter().map(|v| format!("{:.3}:{:.3}:{:?}", v.place[0], v.place[1], v.clip.unwrap())).collect::<Vec<_>>().join(" ")); }
        let mut set: Vec<[Vertex; 3]> = made[1..].windows(2).map(|w| [made[0], w[0], w[1]]).collect();
        for i in 0..8usize {
            if crate::k(260 + i as u32) { let mut m = made.clone(); m.rotate_left(i % n); set = m[1..].windows(2).map(|w| [m[0], w[0], w[1]]).collect(); }
            for back in [false, true] { if crate::k(if back { 280 } else { 270 } + i as u32) {
                let mut m: std::collections::VecDeque<Vertex> = made.iter().copied().collect(); m.rotate_left(i % n);
                let mut o = vec![]; let mut b = back; o.extend(m.pop_front());
                while !m.is_empty() { o.extend(if b { m.pop_back() } else { m.pop_front() }); b = !b; }
                set = o.windows(3).enumerate().map(|(k, w)| if (k % 2 == 0) != back { [w[0], w[1], w[2]] } else { [w[1], w[0], w[2]] }).collect();
            } }
        }
        for piece in set {
            if self.pipeline.cull.keeps(area(&piece)) {
                self.perspective(target, &piece, flat);
            }
        }
    }

    /// 切った後の、変換する頂点の三角形を描く。
    ///
    /// # 契約
    /// - 後: 切り取りの空間で一番左の頂点から始めた平面の値で描いた @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    #[flux_rs::spec(fn(&Self, &mut Target, &[Vertex; _], Option<[f32; _]>))]
    fn perspective(&self, target: &mut Target<'_>, corners: &[Vertex; 3], flat: Option<Rgba>) {
        if crate::k(1000) { for v in corners.iter() { eprintln!("V {} {} {} {:?}", v.place[0], v.place[1], v.values.rhw(), v.values.colour()); } }
        let left = |vertex: &Vertex| vertex.clip.map_or(0.0, |[x, _, _, _]| x);
        let [a, b, c] = *corners;
        let turned = if crate::k(91) { [a, b, c] } else if crate::k(92) { [b, c, a] } else if crate::k(93) { [c, a, b] } else if left(&b) < left(&a) && left(&b) <= left(&c) {
            [b, c, a]
        } else if left(&c) < left(&a) && left(&c) < left(&b) {
            [c, a, b]
        } else {
            [a, b, c]
        };
        let snapped = turned.map(|vertex| snap(vertex.place));
        let places = Places::new(if crate::k(94) { turned.map(|v| v.place) } else { snapped.map(super::cover::places) });
        let weighed = turned.map(|vertex| vertex.values.weighed(vertex.values.rhw()));
        let planes = Values::gathered(weighed.each_ref(), |values| places.zeroed(values));
        self.fill(target, snapped, &Slopes { planes, quad: planes, near: Near::Scaled, flat });
    }

    /// 変換した頂点の三角形を描く。
    ///
    /// # 契約
    /// - 後: 描く先の外へ出ていれば切った部分を描いた @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    #[flux_rs::spec(fn(&Self, &mut Target, &[Vertex; _], Option<[f32; _]>))]
    fn placed(&self, target: &mut Target<'_>, corners: &[Vertex; 3], flat: Option<Rgba>, seen: [bool; 3]) {
        if crate::k(1000) { for v in corners.iter() { eprintln!("O {} {} {} {:?}", v.place[0], v.place[1], v.values.rhw(), v.values.colour()); } }
        let near = corners.iter().any(|vertex| vertex.values.rhw() != 1.0);
        let [a, b, c] = corners.map(|vertex| Corner { place: vertex.place, values: if near { vertex.values.weighed(vertex.values.rhw()) } else { vertex.values } });
        // 左の、同じなら上の頂点から始める。
        let View { width, height, .. } = self.pipeline.view;
        let size = [width, height].map(f32::from);
        let whole = clip::fits(&corners.map(|v| v.place), size);
        let key = |i: usize| -> [f32; 2] { let v = &corners[i]; let [x, y] = v.place; if seen[i] && (!whole || crate::k(312)) && !crate::k(310) { [(x / (size[0] * 0.5) - 1.0) / if crate::k(311) { 1.0 } else { v.values.rhw() }, y] } else { [x, y] } };
        let [ka, kb, kc] = [key(0), key(1), key(2)];
        let turned = if kb < ka && !(kc < kb) {
            [b, c, a]
        } else if kc < ka && kc < kb {
            [c, a, b]
        } else {
            [a, b, c]
        };
        let mut turned = turned;
        let mut spin = 0;
        if !clip::fits(&turned.map(|corner| corner.place), size) { if let Some(r) = crate::turn_of() { turned.rotate_left(r % 3); spin = r / 3; } }
        if crate::k(1001) { eprintln!("G {} {:?} {:?} {:?}", crate::TRI.load(std::sync::atomic::Ordering::Relaxed), seen, corners.map(|c| c.place), turned.map(|c| c.place)); }
        let pieces = if clip::fits(&turned.map(|corner| corner.place), size) { vec![turned] } else { clip::on_screen(&turned, size, near, spin) };
        for piece in pieces {
            if crate::k(1000) { for v in piece.iter() { eprintln!("V {} {} {} {:?}", v.place[0], v.place[1], v.values.rhw(), v.values.colour()); } }
            let places = Places::new(piece.map(|corner| corner.place));
            let values = piece.each_ref().map(|corner| &corner.values);
            let surface = Slopes {
                planes: Values::gathered(values, |values| if crate::k(6) { places.zeroed(values) } else { places.cornered(values) }),
                quad: Values::gathered(values, |values| if crate::k(7) { places.cornered(values) } else { places.zeroed(values) }),
                near: if near { Near::Divided } else { Near::Even },
                flat,
            };
            self.fill(target, piece.map(|corner| snap(corner.place)), &surface);
        }
    }

    /// 頂点 `corners` の三角形の、ビューポートの中の画素を描く。
    ///
    /// # 契約
    /// - 後: 覆う画素が値の元 `surface` の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    #[flux_rs::spec(fn(&Self, &mut Target, [Point<i32>; _], &Slopes))]
    fn fill(&self, target: &mut Target<'_>, corners: [Point<i32>; 3], surface: &Slopes) {
        if crate::k(1000) { eprintln!("T {:?}", corners.map(|p| (p.x as f32 / 256.0, p.y as f32 / 256.0))); }
        let Some(cover) = Cover::new(corners) else { return };
        let [columns, rows] = self.window.clone();
        for row in cover.rows(rows) {
            for column in cover.span(row, columns.clone()) {
                self.dot(target, [column, row], &surface.spot([column, row]));
            }
        }
    }
}

/// 画面の三角形 `corners` の、時計回りが正の面積の二倍。
///
/// # 契約
/// - 後: 倍精度の外積 @test(sake::guests d3d8scene::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Vertex; _]) -> f64)]
fn area(corners: &[Vertex; 3]) -> f64 {
    let [[ax, ay], [bx, by], [cx, cy]] = corners.each_ref().map(|vertex| vertex.place.map(f64::from));
    (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
}
