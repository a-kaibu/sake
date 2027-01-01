//! 縁を滑らかにした三角形を、標本で塗る。

use crate::state::unit_coords;
use super::*;

impl Painter<'_> {
    /// 奥行きの面の単位にした、角 `corner` の窓の奥行き。
    ///
    /// # 契約
    /// - 後: 32 ビットの面では 2 の 32 乗、16 ビットの面では 32767 を掛けた単精度の値 @test(sake-gl shape::tests::smooth_shapes_cover_their_edges)
    pub(super) fn deep(&self, corner: &Corner) -> f32 {
        let [_, _, z, w] = corner.clip;
        let [near, far] = self.groups.viewport.depth.map(f64::from);
        let range = match self.format.depth {
            Depth::Bits32 | Depth::Unorm16 | Depth::Unorm24 => 4_294_967_296.0,
            Depth::Bits16 => 32767.0,
        };
        let [scale, center] = [(far - near) / 2.0 * range, f64::midpoint(near, far) * range].map(crate::number::narrow);
        if w == 1.0 { z * scale + center } else { (z * scale) * (1.0 / w) + center }
    }

    /// 成分の倍率の色の、切った三角形 `corners` を、一辺 `side` の標本で塗る。
    ///
    /// # 契約
    /// - 後: 色・霧・奥行きは、内側の標本の中央での平面の値 @test(sake-gl shape::tests::smooth_shapes_cover_their_edges)
    #[flux_rs::spec(fn(&mut Self, [Corner; 3], u8))]
    pub(super) fn soft_triangle(&mut self, corners: [Corner; 3], side: u8) {
        let (viewport, [_, high], scales) = (self.groups.viewport.area, self.size, self.scales());
        let [(a, p), (b, q), (c, r)] = by_row(corners.map(|corner| (corner, Place::new(corner.clip, viewport, high))));
        let (corners, places) = ([a, b, c], [p, q, r]);
        if flat([p.x, p.y], [q.x, q.y], [r.x, r.y]) {
            return;
        }
        let [first, second, third] = &corners;
        self.lay_across([first, second, third]);
        let [red, green, blue, alpha] = channels(corners.map(|corner| corner.color)).map(|values| Level::new(places, values));
        let one = a.color == b.color && b.color == c.color && self.is_flat();
        let fog = self.has(Cap::Fog).then(|| Level::new(places, corners.map(|corner| corner.fog)));
        let depth = self.has(Cap::DepthTest).then(|| Level::new(places, corners.map(|corner| self.deep(&corner))));
        let coords = self.is_dressed().then(|| channels(corners.map(|corner| unit_coords(&corner.coords, self.first_unit()))).map(|values| Level::new(places, values)));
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
                    Depth::Unorm16 | Depth::Unorm24 => crate::frame::stored_depth(value >> 1, self.format.depth),
                })
            }).absent(Absent::Unset, Distance::Window(0.0));
            self.tile(&Fragment { x: patch.x, y: high.saturating_sub(1).saturating_sub(patch.down), color, distance, rounding, figure: Figure::Area }, worn.as_ref());
        });
    }
}

/// 三つの角の色を、成分ごとの三つの値に並べ替える。
///
/// # 契約
/// - 後: 赤・緑・青・アルファごとの、角の順の値 @test(sake-gl shape::tests::smooth_shapes_cover_their_edges)
const fn channels([[r0, g0, b0, a0], [r1, g1, b1, a1], [r2, g2, b2, a2]]: [[f32; 4]; 3]) -> [[f32; 3]; 4] {
    [[r0, r1, r2], [g0, g1, g2], [b0, b1, b2], [a0, a1, a2]]
}
