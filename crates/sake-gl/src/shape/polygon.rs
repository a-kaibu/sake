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
use crate::shape::corner::{Corner, Corners, area, cut, zip};
use crate::shape::fill::{Lift, Post, Sheet, Slant, Tilt, triangle};
use crate::shape::grid::Window;
use crate::shape::painter::Painter;
use crate::state::Polygon;
use crate::shape::smooth::{Level, Place, by_row, covered_index, flat, patches};
use crate::shape::thread::End;
use crate::shape::loom::Loom;
use crate::texture::cloth::{Slopes, Coords, Quick, Worn};

mod fill;
mod quad;
mod soft;

impl Painter<'_> {
    /// 頂点 `vertices` の、見せる面の色の角と、表か。
    ///
    /// # 契約
    /// - 拒む: GL_CULL_FACE が描かない面と、目の後ろに角があって何も残らない多角形は `None`
    /// - 後: 裏なら、あれば裏の色 @test(sake-gl shape::tests::polygons_know_their_face)
    fn faced(&self, vertices: &[Vertex]) -> Option<(Corners, bool)> {
        let corners: Corners = vertices.iter().map(|vertex| vertex.corner).collect();
        let front = shown(&self.groups.polygon, self.has(Cap::CullFace), &corners)?;
        Some((if front { corners } else { vertices.iter().map(|vertex| Corner { color: vertex.back.absent(Absent::Unset, vertex.corner.color), ..vertex.corner }).collect() }, front))
    }

    /// 四角形を描く。
    ///
    /// # 契約
    /// - 後: 滑らかで、掛かっている割合がアルファに現れない一色の真っ直ぐな矩形は、少しでも掛かる画素を全て塗る。他は多角形と同じ @test(sake-gl shape::tests::smooth_shapes_cover_their_edges)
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
        if self.pen.is_programmed() || self.is_dressed() || !(self.is_softened() && unseen && square && even && filled) {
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
    #[flux_rs::spec(fn(&mut Self, &[Vertex], usize))]
    pub(super) fn polygon(&mut self, vertices: &[Vertex], leading: usize) {
        let Some((mut corners, front)) = self.faced(vertices) else { return };
        self.pen.turned(front);
        let mut fogged = corners.clone();
        for corner in &mut fogged {
            corner.color = self.fogged(corner);
        }
        let [front_mode, back_mode] = self.groups.polygon.modes;
        let mode = if front { front_mode } else { back_mode };
        if mode == PolygonMode::Fill && self.is_softened() {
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
}

/// w で割った座標で、角 `corners` の多角形の見せる面。表なら真。`culling` は GL_CULL_FACE の入り切り。
///
/// # 契約
/// - 拒む: GL_CULL_FACE が描かない面と、目の後ろに角があって何も残らない多角形は `None`
/// - 後: 面積の符号が glFrontFace の回りなら真 @test(sake-gl shape::tests::polygons_know_their_face)
#[must_use]
pub(crate) fn shown(polygon: &Polygon, culling: bool, corners: &[Corner]) -> Option<bool> {
    let behind = corners.iter().any(|corner| {
        let [_, _, _, w] = corner.clip;
        w <= 0.0
    });
    let turned = |corners: &[Corner]| (area(corners) > 0.0) == (polygon.front == Winding::Ccw);
    let front = if behind {
        let seen = cut(corners).corners;
        if seen.len() < 3 {
            return None;
        }
        turned(&seen)
    } else {
        turned(corners)
    };
    let hidden = match polygon.cull {
        Face::Front => front,
        Face::Back => !front,
        Face::FrontAndBack => true,
    };
    (!(hidden && culling)).then_some(front)
}

/// 色に成分の倍率 `scales` を掛けた角 `corners`。
///
/// # 契約
/// - 後: 色の他は同じ角 @test(sake-gl shape::tests::smooth_shapes_cover_their_edges)
fn scaled(corners: &[Corner], scales: [f32; 4]) -> Corners {
    corners.iter().map(|corner| Corner { color: zip(corner.color, scales, |color, scale| color * scale), ..*corner }).collect()
}
