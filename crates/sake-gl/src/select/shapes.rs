//! 選択の間の形の当たり: 見える範囲と切り取る面で切った角の、窓の奥行き (guest/glselect.golden、Windows 実機)。

use crate::enable::Cap;
use crate::names::Primitive;
use crate::shape::camera::Vertex;
use crate::shape::corner::{Corner, Corners, cut, within_planes, within_view};
use crate::shape::grid::Window;
use crate::shape::pieces::{Pieces, Run, pieces};
use crate::shape::polygon::shown;
use crate::state::Groups;

/// 形 `primitive` の頂点 `vertices` の、当たる所の記録の値を順に `hit` へ渡す。画素は見ないので、塗り方・大きさ・太さ・検査は当たりを変えない。
///
/// # 契約
/// - 後: 点は見える範囲の中の点、線は切って残る両端、多角形は描かない面でなければ切って残る角の奥行き @test(shapes_hit_where_they_remain)
pub(crate) fn hits(groups: &Groups, primitive: Primitive, vertices: &[Vertex], hit: impl FnMut(u32)) {
    let mut sought = Sought { groups, window: Window::new(&groups.viewport, 0), hit };
    pieces(primitive, vertices, &mut sought);
}

/// 当たりを調べるもの。
struct Sought<'a, F> {
    groups: &'a Groups,
    window: Window,
    hit: F,
}

impl<F: FnMut(u32)> Sought<'_, F> {
    /// 残った角 `corners` が当たる。
    fn keep(&mut self, corners: &[Corner]) {
        for corner in corners {
            let [_, _, z] = Window::divide(corner.clip);
            (self.hit)(super::recorded(self.window.depth(z)));
        }
    }

    /// 多角形 `vertices` が当たる。描かない面は当たらない。
    fn area(&mut self, vertices: &[Vertex]) {
        let corners: Corners = vertices.iter().map(|vertex| vertex.corner).collect();
        if shown(&self.groups.polygon, self.groups.enables.has(Cap::CullFace), &corners).is_some() {
            self.keep(&cut(&corners).corners);
        }
    }
}

impl<F: FnMut(u32)> Pieces for Sought<'_, F> {
    fn on_point(&mut self, vertex: &Vertex) {
        if vertex.corner.seen() {
            self.keep(&[vertex.corner]);
        }
    }

    fn on_line(&mut self, ends: [Corner; 2], _: Run) {
        if let Some(ends) = within_planes(ends).and_then(within_view) {
            self.keep(&ends);
        }
    }

    fn on_triangle(&mut self, corners: &[Vertex; 3]) {
        self.area(corners);
    }

    fn on_banded(&mut self, corners: &[Vertex; 4]) {
        self.area(corners);
    }

    fn on_quad(&mut self, corners: &[Vertex; 4]) {
        self.area(corners);
    }

    fn on_polygon(&mut self, corners: &[Vertex]) {
        self.area(corners);
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_geom::Size;

    use super::hits;
    use crate::format::Number;
    use crate::names::Primitive;
    use crate::shape::camera::Vertex;
    use crate::shape::corner::{Corner, PLANES};
    use crate::state::{Groups, UNITS};

    fn vertex([x, y]: [f32; 2]) -> Vertex {
        Vertex { corner: Corner { clip: [x, y, 0.0, 1.0], color: [0.0; 4], eye: 0.0, fog: 1.0, coords: [[0.0; 4]; UNITS], inner: [0.0; PLANES], edge: true }, back: None, generic: 0 }
    }

    proptest! {
        /// 点は見える範囲の中だけが、線と三角形は中の角があれば当たる。
        #[test]
        fn shapes_hit_where_they_remain(ends in proptest::array::uniform3(proptest::array::uniform2(-3.0f32..3.0))) {
            let groups = Groups::new(Number::new(1).unwrap().format(), Size { width: 8, height: 8 });
            let vertices = ends.map(vertex);
            let inside = |[x, y]: [f32; 2]| x.abs() <= 1.0 && y.abs() <= 1.0;
            let count = |primitive| {
                let mut hit = 0usize;
                hits(&groups, primitive, &vertices, |_| hit = hit.saturating_add(1));
                hit
            };
            prop_assert_eq!(count(Primitive::Points), ends.into_iter().filter(|end| inside(*end)).count());
            prop_assert!(!ends.into_iter().any(inside) || count(Primitive::Triangles) > 0);
            let outside = |side: fn([f32; 2]) -> bool| ends.into_iter().all(side);
            if outside(|[x, _]| x > 1.0) || outside(|[x, _]| x < -1.0) || outside(|[_, y]| y > 1.0) || outside(|[_, y]| y < -1.0) {
                prop_assert_eq!((count(Primitive::Triangles), count(Primitive::LineStrip)), (0, 0));
            }
        }
    }
}
