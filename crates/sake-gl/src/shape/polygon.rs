//! 多角形を描く (kikizake の opengl の prim-*・poly-*・polymode-*・raster-mode-*・raster-open-*・render-caps-*、Windows 実機)。

use sake_geom::Point;
use sake_num::{Absent, OrAbsent};
use crate::enable::Cap;
use crate::format::Depth;
use crate::frame::pen::{Distance, Fragment, Rounding, Figure};
use crate::frame::{Bounds, indexed};
use crate::names::{Face, HintMode, HintTarget, PolygonMode, Winding};
use crate::number::{wide, word};
use crate::shape::camera::Vertex;
use crate::shape::corner::{Corner, area, cut, zip};
use crate::shape::fill::{Lift, Post, Sheet, Slant, Tilt, triangle};
use crate::shape::grid::Window;
use crate::shape::painter::Painter;
use crate::shape::smooth::{Level, Place, by_row, covered_index, flat, patches};
use crate::shape::thread::End;
use crate::shape::loom::Loom;
use crate::texture::cloth::{Slopes, Coords, Quick, Worn};

impl Painter<'_> {
    /// w で割った座標での、角 `corners` の多角形が表か。
    ///
    /// # 契約
    /// - 後: 面積の符号が glFrontFace の回りなら真 @test(sake-gl shape::tests::polygons_know_their_face)
    ///
    /// 篩型で絞らない: どの値でも
    fn is_front(&self, corners: &[Corner]) -> bool {
        (area(corners) > 0.0) == (self.groups.polygon.front == Winding::Ccw)
    }

    /// 頂点 `vertices` の、見せる面の色の角と、表か。
    ///
    /// # 契約
    /// - 拒む: GL_CULL_FACE が描かない面と、目の後ろに角があって何も残らない多角形は `None`
    /// - 後: 裏なら、あれば裏の色 @test(sake-gl shape::tests::polygons_know_their_face)
    ///
    /// 篩型で絞らない: どの値でも
    fn faced(&self, vertices: &[Vertex]) -> Option<(Vec<Corner>, bool)> {
        let corners: Vec<Corner> = vertices.iter().map(|vertex| vertex.corner).collect();
        let behind = corners.iter().any(|corner| {
            let [_, _, _, w] = corner.clip;
            w <= 0.0
        });
        let front = if behind {
            let seen = cut(&corners).corners;
            if seen.len() < 3 {
                return None;
            }
            self.is_front(&seen)
        } else {
            self.is_front(&corners)
        };
        let hidden = match self.groups.polygon.cull {
            Face::Front => front,
            Face::Back => !front,
            Face::FrontAndBack => true,
        };
        if hidden && self.has(Cap::CullFace) {
            return None;
        }
        Some((if front { corners } else { vertices.iter().map(|vertex| Corner { color: vertex.back.absent(Absent::Unset, vertex.corner.color), ..vertex.corner }).collect() }, front))
    }

    /// 四角形を描く。
    ///
    /// # 契約
    /// - 後: 滑らかで、掛かっている割合がアルファに現れない一色の真っ直ぐな矩形は、少しでも掛かる画素を全て塗る。他は多角形と同じ @test(sake-gl shape::tests::smooth_shapes_cover_their_edges)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの値でも
    #[flux_rs::spec(fn(&mut Self, &[Vertex; 4]))]
    pub(super) fn quad(&mut self, vertices: &[Vertex; 4]) {
        let [a, b, c, d] = vertices.map(|vertex| vertex.corner);
        let unseen = self.format.alpha_bits() == 0 && !self.has(Cap::Blend) && !self.has(Cap::AlphaTest);
        let ([x0, y0, z, w], [x1, y1, ..], [x2, y2, ..], [x3, y3, ..]) = (a.clip, b.clip, c.clip, d.clip);
        let square = x0 == x3 && x1 == x2 && y0 == y1 && y2 == y3 && w == 1.0;
        let even = [b, c, d].iter().all(|corner| {
            let [_, _, depth, scale] = corner.clip;
            depth == z && scale == w && self.fogged(corner) == self.fogged(&a)
        });
        let filled = self.groups.polygon.modes == [PolygonMode::Fill; 2] && vertices.iter().all(|vertex| vertex.back.is_none());
        if self.is_dressed() || !(self.has(Cap::PolygonSmooth) && unseen && square && even && filled) {
            self.polygon(vertices, 3);
            return;
        }
        if self.faced(vertices).is_none() || !(-1.0..=1.0).contains(&z) {
            return;
        }
        let ([left, bottom], [right, top]) = (self.window.place([x0.min(x1), y0.min(y2), z, w]), self.window.place([x0.max(x1), y0.max(y2), z, w]));
        let ([x, y], [across, up]) = (self.window.origin, self.window.size);
        let range = |from: f64, to: f64, low: f64, high: f64, bounds: (u32, u32)| {
            let whole = |at: f64| word(wide(at));
            whole(from.max(low).max(0.0).floor()).max(bounds.0)..whole(to.min(high).ceil()).min(bounds.1)
        };
        let bounds = self.pen.bounds();
        let (distance, color) = (self.lifted(self.window.depth(z)), self.fogged(&d));
        for y in range(bottom, top, y, y + up, (bounds.bottom, bounds.top)) {
            for x in range(left, right, x, x + across, (bounds.left, bounds.right)) {
                self.tile(&Fragment { x, y, color, distance, rounding: self.span(), figure: Figure::Area }, None);
            }
        }
    }

    /// 頂点 `vertices` の多角形を描く。平らに塗るときの色は `leading` 番の頂点のもの。
    ///
    /// # 契約
    /// - 後: 表か裏の glPolygonMode の描き方の多角形 @test(sake-gl shape::tests::shapes_join_their_vertices) @test(sake-gl shape::tests::outlines_follow_the_edge_flags)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号が無ければ何も描かない
    #[flux_rs::spec(fn(&mut Self, &[Vertex], usize))]
    pub(super) fn polygon(&mut self, vertices: &[Vertex], leading: usize) {
        let Some((mut corners, front)) = self.faced(vertices) else { return };
        let mut fogged = corners.clone();
        for corner in &mut fogged {
            corner.color = self.fogged(corner);
        }
        let [front_mode, back_mode] = self.groups.polygon.modes;
        let mode = if front { front_mode } else { back_mode };
        if mode == PolygonMode::Fill && self.has(Cap::PolygonSmooth) {
            if self.is_flat() && let Some(color) = corners.get(leading).map(|corner| corner.color) {
                for corner in &mut corners {
                    corner.color = color;
                }
            }
            self.soften(&corners);
            return;
        }
        if self.is_flat() {
            let Some(color) = corners.get(leading).map(|corner| corner.color) else { return };
            for (corner, raw) in fogged.iter_mut().zip(&corners) {
                corner.color = self.fogged(&Corner { color, ..*raw });
            }
        }
        match mode {
            PolygonMode::Fill => self.fill(&fogged),
            PolygonMode::Line => self.outline(&fogged),
            PolygonMode::Point => self.dots(&fogged),
        }
    }

    /// 一つの奥行き `depth` の多角形の、ずれを足した奥行き。
    ///
    /// # 契約
    /// - 後: GL_POLYGON_OFFSET_FILL が切れていれば同じ奥行き。16 ビットの面では 1/32767 の整数で足し、範囲の外は 0 @test(sake-gl shape::tests::offsets_move_the_depth)
    ///
    /// 篩型で絞らない: どの奥行きでも
    fn lifted(&self, depth: f32) -> Distance {
        if !self.has(Cap::PolygonOffsetFill) {
            return Distance::Window(depth);
        }
        let units = self.groups.polygon.offset_units;
        match self.format.depth {
            Depth::Bits32 => Distance::Window(depth + units * f32::EPSILON),
            Depth::Bits16 => {
                let value = (depth * 32767.0 + units).floor();
                Distance::Stored(if value < 32768.0 { wide(f64::from(value)) << 1 } else { 0 })
            }
        }
    }

    /// 傾いた多角形の奥行きのずれ。
    ///
    /// # 契約
    /// - 後: glPolygonOffset の係数と、面の一番小さい違いを掛けた定数 @test(sake-gl shape::tests::offsets_move_the_depth)
    fn lift(&self) -> Lift {
        let least = match self.format.depth {
            Depth::Bits32 => f32::EPSILON,
            Depth::Bits16 => 1.0 / 32767.0,
        };
        Lift { factor: self.groups.polygon.offset_factor, units: self.groups.polygon.offset_units * least }
    }

    /// 角 `corner` の格子の点と、窓の奥行き。
    ///
    /// # 契約
    /// - 後: 窓の座標 @test(sake-gl shape::tests::slanted_shapes_change_their_depth)
    fn post(&self, corner: &Corner) -> Post {
        let [_, _, z] = Window::divide(corner.clip);
        Post { spot: self.window.spot(corner.clip), depth: self.window.depth(z) }
    }

    /// 多角形の画素を、模様を通して書く。
    ///
    /// # 契約
    /// - 後: GL_POLYGON_STIPPLE が入っていれば、模様のビットの立つ画素だけ @test(sake-gl shape::tests::polygons_show_their_stipple)
    /// - 変える: self
    fn tile(&mut self, fragment: &Fragment, worn: Option<&Worn>) {
        let row = self.groups.stipple.iter().cycle().nth(crate::number::index(fragment.y & 31)).copied().absent(Absent::Empty, 0);
        if !self.has(Cap::PolygonStipple) || row >> (fragment.x & 31) & 1 != 0 {
            self.pen.put_on(fragment, worn);
        }
    }

    /// 角 `corners` の多角形を塗る。
    ///
    /// # 契約
    /// - 後: 見える範囲で切り、初めの角からの三角形に分けて塗る。一つの面を 3 度以上横切る凹んだ多角形は描かない @test(sake-gl shape::tests::shapes_join_their_vertices) @test(sake-gl shape::tests::slanted_shapes_change_their_depth)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの値でも
    #[flux_rs::spec(fn(&mut Self, &[Corner]))]
    fn fill(&mut self, corners: &[Corner]) {
        let Some(depth) = corners.first().map(|corner| self.post(corner).depth) else { return };
        let slant = (self.has(Cap::DepthTest) && corners.iter().any(|corner| self.post(corner).depth != depth))
            .then(|| Slant { bits: self.format.depth, lift: if self.has(Cap::PolygonOffsetFill) { self.lift() } else { Lift::NONE } });
        let mixed = corners.iter().zip(corners.iter().skip(1)).any(|(a, b)| a.color != b.color);
        let dressed = self.is_dressed();
        let seen = if dressed { cut(&scaled(corners, self.scales())) } else { cut(corners) };
        let Some((first, rest)) = seen.corners.split_first().filter(|_| seen.crossings <= 2) else { return };
        let rounding = if dressed { Rounding::Scaled } else if mixed { Rounding::Span } else { self.span() };
        let quick = self.pen.cloth().and_then(|cloth| cloth.quick(self.format, self.groups));
        let (plain, bounds, fogged) = (self.lifted(depth), self.pen.bounds(), dressed && self.has(Cap::Fog));
        for [second, third] in rest.array_windows() {
            let posts = [first, second, third].map(|corner| self.post(corner));
            let colors = [first.color, second.color, third.color];
            let sheet = (first.color != second.color || first.color != third.color).then(|| Sheet::new(posts.map(|post| post.spot), colors));
            let mut loom = dressed.then(|| Loom::new(posts.map(|post| post.spot), [first, second, third].map(super::corner::Corner::woven))).flatten();
            if let Some(loom) = &loom {
                // 速い道は、NICEST でなければ割る数の変わり方を書かない。
                if quick.is_some() && self.groups.hints.get(HintTarget::PerspectiveCorrection) != HintMode::Nicest {
                    let flat = Loom::new(posts.map(|post| post.spot), [first, second, third].map(|corner| {
                        let [s, t, ..] = corner.coords;
                        [s, t, 1.0]
                    }));
                    if let Some(Slopes { across: [s, t, _], up: [u, v, _] }) = flat.map(|flat| flat.slopes()) {
                        let ([.., q], [.., w]) = (self.slopes.across, self.slopes.up);
                        *self.slopes = Slopes { across: [s, t, q], up: [u, v, w] };
                    }
                } else {
                    *self.slopes = loom.slopes();
                }
            }
            let fog = fogged.then(|| Sheet::new(posts.map(|post| post.spot), [first, second, third].map(|corner| [corner.fog; 4])));
            triangle(posts, bounds, slant, |x, y, stored| {
                let color = sheet.as_ref().map(|sheet| sheet.at(Point { x, y })).absent(Absent::Declined, first.color);
                let fragment = Fragment { x, y, color, distance: stored.map(Distance::Stored).absent(Absent::Declined, plain), rounding, figure: Figure::Area };
                let Some(coords) = loom.as_mut().map(|loom| loom.at(Point { x, y })) else {
                    self.tile(&fragment, None);
                    return;
                };
                let left = fog.as_ref().map(|fog| {
                    let [left, ..] = fog.at(Point { x, y });
                    left
                });
                self.spread(&fragment, Worn { coords, left }, quick);
            });
        }
    }

    /// 多角形の画素 `fragment` に、`worn` の所のテクスチャを貼って描く。`quick` は速い道。
    ///
    /// # 契約
    /// - 後: 速い道なら、バイトで合わせた色を、混ぜるときはそのアルファの重みで混ぜる @test(sake-gl texture::cloth::tests::quick_spans_multiply_bytes)
    fn spread(&mut self, fragment: &Fragment, worn: Worn, quick: Option<Quick>) {
        let Some(bytes) = quick.zip(self.pen.cloth()).map(|(quick, cloth)| cloth.rushed(quick, fragment.color, &worn.coords)) else {
            self.tile(fragment, Some(&worn));
            return;
        };
        let [_, _, _, alpha] = bytes;
        let rounding = if self.has(Cap::Blend) { Rounding::Weighted(alpha) } else { Rounding::Scaled };
        self.tile(&Fragment { color: bytes.map(f32::from), rounding, ..*fragment }, None);
    }

    /// 切った多角形 `corners` の、角ごとの辺の奥行きのずれ。
    ///
    /// # 契約
    /// - 後: `cap` と奥行きの検査が入っていなければ 0。初めの角からの三角形のずれを、辺の属する三角形ごとに @test(sake-gl shape::tests::offsets_move_the_depth)
    ///
    /// 篩型で絞らない: どの値でも
    fn lifts(&self, corners: &[Corner], cap: Cap) -> Vec<f32> {
        let Some((first, rest)) = corners.split_first().filter(|_| self.has(cap) && self.has(Cap::DepthTest)) else { return vec![0.0; corners.len()] };
        let of = |second: &Corner, third: &Corner| self.lift().of(Tilt::new([first, second, third].map(|corner| self.post(corner))));
        let fan: Vec<f32> = rest.array_windows().map(|[second, third]| of(second, third)).collect();
        fan.first().into_iter().chain(&fan).chain(fan.last()).copied().collect()
    }

    /// 角 `corners` の多角形の、角だけを点で描く。
    ///
    /// # 契約
    /// - 後: 見える範囲で切った多角形の、縁の印のある角 @test(sake-gl shape::tests::outlines_follow_the_edge_flags)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの値でも
    #[flux_rs::spec(fn(&mut Self, &[Corner]))]
    fn dots(&mut self, corners: &[Corner]) {
        let seen = cut(corners).corners;
        for (corner, lift) in seen.iter().zip(self.lifts(&seen, Cap::PolygonOffsetPoint)).filter(|(corner, _)| corner.edge) {
            self.point(corner, lift);
        }
    }

    /// 角 `corners` の多角形の、縁だけを線で描く。色には霧が掛かっている。
    ///
    /// # 契約
    /// - 後: 見える範囲で切った多角形の、縁の印のある辺。太い線と滑らかな線の色は成分の倍率を掛けてから切る。太い線で、切れておらず印が揃っていれば GL_LINE_LOOP と同じ道 @test(sake-gl shape::tests::outlines_follow_the_edge_flags)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの値でも
    #[flux_rs::spec(fn(&mut Self, &[Corner]))]
    fn outline(&mut self, corners: &[Corner]) {
        if self.is_dressed() {
            self.hem(corners);
            return;
        }
        let (scales, thick) = (self.scales(), self.groups.line.width != 1.0 || self.has(Cap::LineSmooth));
        let seen = cut(&if thick { scaled(corners, scales) } else { corners.to_vec() });
        let lifts = self.lifts(&seen.corners, Cap::PolygonOffsetLine);
        let looped = thick && !seen.changed && seen.corners.iter().all(|corner| corner.edge);
        let edges = if looped { corners } else { &seen.corners };
        self.counted = 0;
        for (at, ((from, to), lift)) in edges.iter().zip(edges.iter().cycle().skip(1)).zip(lifts).enumerate().filter(|(_, ((from, _), _))| from.edge) {
            let back = |corner: &Corner| Corner { color: zip(corner.color, scales, |color, scale| color / scale), ..*corner };
            if looped && !self.has(Cap::Fog) {
                self.segment([*from, *to], at == 0, lift);
            } else if looped || !thick {
                self.stroke([*from, *to], lift, self.span());
            } else if self.is_threaded() {
                self.thread([from, to].map(|corner| End::new(corner, [1.0; 4])), at == 0, None);
            } else {
                self.stroke([back(from), back(to)], lift, self.span());
            }
        }
    }

    /// 輪郭に、テクスチャを貼る線を描く。
    ///
    /// # 契約
    /// - 後: 切り取った輪郭の、印のある辺を、続いた線として描く @test(sake-gl texture::cloth::tests::cloths_dress_their_fragments)
    #[flux_rs::spec(fn(&mut Self, &[Corner]))]
    fn hem(&mut self, corners: &[Corner]) {
        let seen = cut(corners);
        let lifts = self.lifts(&seen.corners, Cap::PolygonOffsetLine);
        // 切った後の角は、切り取る面でもう一度は切らない。
        let edges: Vec<Corner> = if seen.changed { seen.corners.iter().map(|corner| Corner { inner: [0.0; 6], ..*corner }).collect() } else { corners.to_vec() };
        self.counted = 0;
        for (at, ((from, to), lift)) in edges.iter().zip(edges.iter().cycle().skip(1)).zip(lifts).enumerate().filter(|(_, ((from, _), _))| from.edge) {
            self.segment([*from, *to], at == 0, lift);
        }
    }

    /// 角 `corners` の多角形を、掛かっている割合を付けて塗る。
    ///
    /// # 契約
    /// - 後: 見える範囲で切った多角形の三角形ごとに、標本の一つでも入る画素。割合はアルファに掛かる @test(sake-gl shape::tests::smooth_shapes_cover_their_edges)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの値でも
    #[flux_rs::spec(fn(&mut Self, &[Corner]))]
    fn soften(&mut self, corners: &[Corner]) {
        let seen = cut(&scaled(corners, self.scales()));
        let side = if self.groups.hints.get(HintTarget::PolygonSmooth) == HintMode::Nicest { 8 } else { 4 };
        // 切れていない四角形だけは、二つ目の三角形が三つ目の角から始まる。
        if let ([a, b, c, d], false, 4) = (seen.corners.as_slice(), seen.changed, corners.len()) {
            self.soft_triangle([*a, *b, *c], side);
            self.soft_triangle([*c, *d, *a], side);
            return;
        }
        let Some((first, rest)) = seen.corners.split_first() else { return };
        for [second, third] in rest.array_windows() {
            self.soft_triangle([*first, *second, *third], side);
        }
    }

    /// 奥行きの面の単位にした、角 `corner` の窓の奥行き。
    ///
    /// # 契約
    /// - 後: 32 ビットの面では 2 の 32 乗、16 ビットの面では 32767 を掛けた単精度の値 @test(sake-gl shape::tests::smooth_shapes_cover_their_edges)
    fn deep(&self, corner: &Corner) -> f32 {
        let [_, _, z, w] = corner.clip;
        let [near, far] = self.groups.viewport.depth.map(f64::from);
        let range = match self.format.depth {
            Depth::Bits32 => 4_294_967_296.0,
            Depth::Bits16 => 32767.0,
        };
        let [scale, center] = [(far - near) / 2.0 * range, f64::midpoint(near, far) * range].map(crate::number::narrow);
        if w == 1.0 { z * scale + center } else { (z * scale) * (1.0 / w) + center }
    }

    /// 成分の倍率の色の、切った三角形 `corners` を、一辺 `side` の標本で塗る。
    ///
    /// # 契約
    /// - 後: 色・霧・奥行きは、内側の標本の中央での平面の値 @test(sake-gl shape::tests::smooth_shapes_cover_their_edges)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 一辺は 4 か 8
    #[flux_rs::spec(fn(&mut Self, [Corner; 3], u8))]
    fn soft_triangle(&mut self, corners: [Corner; 3], side: u8) {
        let (viewport, [_, high], scales) = (self.groups.viewport.area, self.size, self.scales());
        let [(a, p), (b, q), (c, r)] = by_row(corners.map(|corner| (corner, Place::new(corner.clip, viewport, high))));
        let (corners, places) = ([a, b, c], [p, q, r]);
        if flat([p.x, p.y], [q.x, q.y], [r.x, r.y]) {
            return;
        }
        let [red, green, blue, alpha] = channels(corners.map(|corner| corner.color)).map(|values| Level::new(places, values));
        let one = a.color == b.color && b.color == c.color && self.is_flat();
        let fog = self.has(Cap::Fog).then(|| Level::new(places, corners.map(|corner| corner.fog)));
        let depth = self.has(Cap::DepthTest).then(|| Level::new(places, corners.map(|corner| self.deep(&corner))));
        let coords = self.is_dressed().then(|| channels(corners.map(|corner| corner.coords)).map(|values| Level::new(places, values)));
        let (numbered, fog_color, fog_index) = (indexed(self.format), zip(self.groups.fog.color, scales, |color, scale| color * scale), self.groups.fog.index);
        let bounds = self.pen.bounds();
        let from_top = Bounds { bottom: high.saturating_sub(bounds.top), top: high.saturating_sub(bounds.bottom), ..bounds };
        let Slopes { across: across_kept, up: up_kept } = *self.slopes;
        patches(places, side, from_top, |patch| {
            let color = if one { a.color } else { [red.at(patch.at), green.at(patch.at), blue.at(patch.at), alpha.at(patch.at)] };
            let [index, _, _, opaque] = color;
            let faded = fog.map(|fog| fog.at(patch.at));
            // 画像の画素と座標の割合から、拾い方と段を決める。
            let worn = coords.map(|[s, t, _, q]| {
                Worn { coords: Coords { at: [s, t, q].map(|level| level.at(patch.at)), across: across_kept, up: up_kept, direct: true }, left: faded }
            });
            let (color, rounding) = if numbered {
                (([covered_index(faded.map(|left| index + (1.0 - left) * fog_index).absent(Absent::Unset, index), patch.cover), 0.0, 0.0, 0.0]), Rounding::Image)
            } else {
                let [red, green, blue, _] = faded.filter(|_| worn.is_none()).map(|left| zip(color, fog_color, |color, fog| left * color + (1.0 - left) * fog)).absent(Absent::Unset, color);
                ([red, green, blue, opaque * patch.cover], Rounding::Scaled)
            };
            let distance = depth.map(|depth| {
                let value = crate::shape::fill::low(crate::shape::smooth::cut(depth.at(patch.at)));
                Distance::Stored(match self.format.depth {
                    Depth::Bits32 => u64::from(value),
                    Depth::Bits16 => u64::from(value & 0xffff) << 1,
                })
            }).absent(Absent::Unset, Distance::Window(0.0));
            self.tile(&Fragment { x: patch.x, y: high.saturating_sub(1).saturating_sub(patch.down), color, distance, rounding, figure: Figure::Area }, worn.as_ref());
        });
    }
}

/// 色に成分の倍率 `scales` を掛けた角 `corners`。
///
/// # 契約
/// - 後: 色の他は同じ角 @test(sake-gl shape::tests::smooth_shapes_cover_their_edges)
///
/// 篩型で絞らない: どの倍率でも
fn scaled(corners: &[Corner], scales: [f32; 4]) -> Vec<Corner> {
    corners.iter().map(|corner| Corner { color: zip(corner.color, scales, |color, scale| color * scale), ..*corner }).collect()
}

/// 三つの角の色を、成分ごとの三つの値に並べ替える。
///
/// # 契約
/// - 後: 赤・緑・青・アルファごとの、角の順の値 @test(sake-gl shape::tests::smooth_shapes_cover_their_edges)
///
/// 篩型で絞らない: どの色でも
const fn channels([[r0, g0, b0, a0], [r1, g1, b1, a1], [r2, g2, b2, a2]]: [[f32; 4]; 3]) -> [[f32; 3]; 4] {
    [[r0, r1, r2], [g0, g1, g2], [b0, b1, b2], [a0, a1, a2]]
}
