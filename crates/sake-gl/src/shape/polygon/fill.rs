//! 多角形の中と縁を塗る。

use crate::shape::grid::{Spot, Sub};
use crate::state::unit_coords;
use super::*;
use crate::shape::corner::Corners;

impl Painter<'_> {
    /// 一つの奥行き `depth` の多角形の、ずれを足した奥行き。
    ///
    /// # 契約
    /// - 後: GL_POLYGON_OFFSET_FILL が切れていれば同じ奥行き。16 ビットの面では 1/32767 の整数で足し、範囲の外は 0 @test(sake-gl shape::tests::offsets_move_the_depth)
    pub(super) fn lifted(&self, depth: f32) -> Distance {
        if !self.has(Cap::PolygonOffsetFill) {
            return Distance::Window(depth);
        }
        let units = self.groups.polygon.offset_units;
        match self.format.depth {
            Depth::Bits32 => Distance::Window(depth + units * f32::EPSILON),
            Depth::Unorm16 => Distance::Window(depth + units / 65535.0),
            Depth::Unorm24 => Distance::Window(depth + units / 16_777_215.0),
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
    pub(super) fn lift(&self) -> Lift {
        let least = match self.format.depth {
            Depth::Bits32 => f32::EPSILON,
            Depth::Bits16 => 1.0 / 32767.0,
            Depth::Unorm16 => 1.0 / 65535.0,
            Depth::Unorm24 => 1.0 / 16_777_215.0,
        };
        Lift { factor: self.groups.polygon.offset_factor, units: self.groups.polygon.offset_units * least }
    }

    /// 角 `corner` の格子の点と、窓の奥行き。
    ///
    /// # 契約
    /// - 後: 窓の座標 @test(sake-gl shape::tests::slanted_shapes_change_their_depth)
    pub(super) fn post(&self, corner: &Corner) -> Post {
        let [_, _, z] = Window::divide(corner.clip);
        Post { spot: self.window.spot(corner.clip), depth: self.window.depth(z) }
    }

    /// 画素に掛かるかと奥行きを決める角。複数の標本の面では、標本の位置が画素の中心に来るようにずらす。色と座標の平面はずらさない。
    ///
    /// # 契約
    /// - 後: 一つの標本の面では [`Painter::post`] @test(sake::guests gl2msaa::the_default_host_matches_windows)
    pub(super) fn covering(&self, corner: &Corner) -> Post {
        let post = self.post(corner);
        let Some([across, up]) = self.sample else { return post };
        let shifted = |at: Sub, by: i8| Sub(at.0.saturating_sub(i64::from(by).saturating_mul(16)));
        Post { spot: Spot { x: shifted(post.spot.x, across), y: shifted(post.spot.y, up) }, ..post }
    }

    /// 多角形の画素を、模様を通して書く。
    ///
    /// # 契約
    /// - 後: GL_POLYGON_STIPPLE が入っていれば、模様のビットの立つ画素だけ @test(sake-gl shape::tests::polygons_show_their_stipple)
    pub(super) fn tile(&mut self, fragment: &Fragment, worn: Option<&Worn>) {
        let row = self.groups.stipple.iter().cycle().nth(crate::number::index(fragment.y & 31)).copied().absent(Absent::Empty, 0);
        if !(self.patterned && self.has(Cap::PolygonStipple)) || row >> (fragment.x & 31) & 1 != 0 {
            self.pen.put_on(fragment, worn);
        }
    }

    /// 角 `corners` の多角形を塗る。
    ///
    /// # 契約
    /// - 後: 見える範囲で切り、初めの角からの三角形に分けて塗る。一つの面を 3 度以上横切る凹んだ多角形は描かない @test(sake-gl shape::tests::shapes_join_their_vertices) @test(sake-gl shape::tests::slanted_shapes_change_their_depth)
    #[flux_rs::spec(fn(&mut Self, &[Corner]))]
    pub(super) fn fill(&mut self, corners: &[Corner]) {
        let Some(depth) = corners.first().map(|corner| self.post(corner).depth) else { return };
        let slant = (self.has(Cap::DepthTest) && corners.iter().any(|corner| self.post(corner).depth != depth))
            .then(|| Slant { bits: self.format.depth, lift: if self.has(Cap::PolygonOffsetFill) { self.lift() } else { Lift::NONE } });
        let mixed = corners.iter().zip(corners.iter().skip(1)).any(|(a, b)| a.color != b.color);
        let dressed = self.is_dressed();
        let seen = if dressed { cut(&scaled(corners, self.scales())) } else { cut(corners) };
        let Some((first, rest)) = seen.corners.split_first().filter(|_| seen.crossings <= 2) else { return };
        let rounding = if dressed { Rounding::Scaled } else if mixed { Rounding::Span } else { self.span() };
        let quick = self.pen.cloth().filter(|_| self.pen.over().next().is_none()).and_then(|cloth| cloth.quick(self.format, self.groups));
        let (plain, bounds, fogged, ties) = (self.lifted(depth), self.pen.bounds(), dressed && self.has(Cap::Fog), self.ties);
        for [second, third] in rest.array_windows() {
            self.lay_across([first, second, third]);
            let posts = [first, second, third].map(|corner| self.covering(corner));
            let spots = [first, second, third].map(|corner| self.post(corner).spot);
            let colors = [first.color, second.color, third.color];
            let sheet = (first.color != second.color || first.color != third.color).then(|| Sheet::new(spots, colors));
            let mut loom = dressed.then(|| Loom::new((spots, ties), [first, second, third].map(|corner| corner.woven(self.first_unit())))).flatten();
            if let Some(loom) = &loom {
                // 速い道は、NICEST でなければ割る数の変わり方を書かない。
                if quick.is_some() && self.groups.hints.get(HintTarget::PerspectiveCorrection) != HintMode::Nicest {
                    let flat = Loom::new((spots, ties), [first, second, third].map(|corner| {
                        let [s, t, ..] = unit_coords(&corner.coords, self.first_unit());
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
            let fog = fogged.then(|| Sheet::new(spots, [first, second, third].map(|corner| [corner.fog; 4])));
            triangle(posts, (bounds, ties), slant, |x, y, stored| {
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
    pub(super) fn spread(&mut self, fragment: &Fragment, worn: Worn, quick: Option<Quick>) {
        let Some(bytes) = quick.zip(self.pen.cloth()).map(|(quick, cloth)| cloth.rushed(quick, fragment.color, &worn.coords)) else {
            self.tile(fragment, Some(&worn));
            return;
        };
        let [_, _, _, alpha] = bytes;
        let rounding = if self.has(Cap::Blend) { Rounding::Weighted(alpha) } else { Rounding::Scaled };
        self.pen.put_span(&Fragment { color: bytes.map(f32::from), rounding, ..*fragment });
    }

    /// 切った多角形 `corners` の、角ごとの辺の奥行きのずれ。
    ///
    /// # 契約
    /// - 後: `cap` と奥行きの検査が入っていなければ 0。初めの角からの三角形のずれを、辺の属する三角形ごとに @test(sake-gl shape::tests::offsets_move_the_depth)
    pub(super) fn lifts(&self, corners: &[Corner], cap: Cap) -> Vec<f32> {
        let Some((first, rest)) = corners.split_first().filter(|_| self.has(cap) && self.has(Cap::DepthTest)) else { return vec![0.0; corners.len()] };
        let of = |second: &Corner, third: &Corner| self.lift().of(Tilt::new([first, second, third].map(|corner| self.post(corner))));
        let fan: Vec<f32> = rest.array_windows().map(|[second, third]| of(second, third)).collect();
        fan.first().into_iter().chain(&fan).chain(fan.last()).copied().collect()
    }

    /// 角 `corners` の多角形の、角だけを点で描く。
    ///
    /// # 契約
    /// - 後: 見える範囲で切った多角形の、縁の印のある角 @test(sake-gl shape::tests::outlines_follow_the_edge_flags)
    #[flux_rs::spec(fn(&mut Self, &[Corner]))]
    pub(super) fn dots(&mut self, corners: &[Corner]) {
        let seen = cut(corners).corners;
        for (corner, lift) in seen.iter().zip(self.lifts(&seen, Cap::PolygonOffsetPoint)).filter(|(corner, _)| corner.edge) {
            self.point(corner, lift);
        }
    }

    /// 角 `corners` の多角形の、縁だけを線で描く。色には霧が掛かっている。
    ///
    /// # 契約
    /// - 後: 見える範囲で切った多角形の、縁の印のある辺。太い線と滑らかな線の色は成分の倍率を掛けてから切る。太い線で、切れておらず印が揃っていれば GL_LINE_LOOP と同じ道 @test(sake-gl shape::tests::outlines_follow_the_edge_flags)
    #[flux_rs::spec(fn(&mut Self, &[Corner]))]
    pub(super) fn outline(&mut self, corners: &[Corner]) {
        if self.is_dressed() {
            self.hem(corners);
            return;
        }
        let (scales, thick) = (self.scales(), self.groups.line.width != 1.0 || self.has(Cap::LineSmooth));
        let seen = cut(&if thick { scaled(corners, scales) } else { Corners::from_slice(corners) });
        let lifts = self.lifts(&seen.corners, Cap::PolygonOffsetLine);
        let looped = thick && !seen.changed && seen.corners.iter().all(|corner| corner.edge);
        let edges = if looped { corners } else { &seen.corners };
        self.counted = 0;
        for (at, ((from, to), lift)) in edges.iter().zip(edges.iter().cycle().skip(1)).zip(lifts).enumerate().filter(|(_, ((from, _), _))| from.edge) {
            let back = |corner: &Corner| Corner { color: zip(corner.color, scales, |color, scale| color / scale), ..*corner };
            if self.sample.is_some() {
                self.strand([*from, *to], false);
            } else if looped && !self.has(Cap::Fog) {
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
    pub(super) fn hem(&mut self, corners: &[Corner]) {
        let seen = cut(corners);
        let lifts = self.lifts(&seen.corners, Cap::PolygonOffsetLine);
        // 切った後の角は、切り取る面でもう一度は切らない。
        let edges: Vec<Corner> = if seen.changed { seen.corners.iter().map(|corner| Corner { inner: [0.0; crate::shape::corner::PLANES], ..*corner }).collect() } else { corners.to_vec() };
        self.counted = 0;
        for (at, ((from, to), lift)) in edges.iter().zip(edges.iter().cycle().skip(1)).zip(lifts).enumerate().filter(|(_, ((from, _), _))| from.edge) {
            self.segment([*from, *to], at == 0, lift);
        }
    }

    /// 角 `corners` の多角形を、掛かっている割合を付けて塗る。
    ///
    /// # 契約
    /// - 後: 見える範囲で切った多角形の三角形ごとに、標本の一つでも入る画素。割合はアルファに掛かる @test(sake-gl shape::tests::smooth_shapes_cover_their_edges)
    #[flux_rs::spec(fn(&mut Self, &[Corner]))]
    pub(super) fn soften(&mut self, corners: &[Corner]) {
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
}
