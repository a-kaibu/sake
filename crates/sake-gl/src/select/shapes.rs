//! 選択の間の形の当たり: 見える範囲と切り取る面で切った角の、窓の奥行き (guest/glselect.golden、Windows 実機)。

use crate::enable::Cap;
use crate::names::Primitive;
use crate::shape::camera::Vertex;
use crate::shape::corner::{Corner, Corners, cut, within_planes, within_view};
use crate::shape::grid::Window;
use crate::shape::pieces::{Piece, pieces};
use crate::shape::polygon::shown;
use crate::state::Groups;

/// 形 `primitive` の頂点 `vertices` の、当たる所の記録の値を順に `hit` へ渡す。画素は見ないので、塗り方・大きさ・太さ・検査は当たりを変えない。
///
/// # 契約
/// - 後: 点は見える範囲の中の点、線は切って残る両端、多角形は描かない面でなければ切って残る角の奥行き @test(shapes_hit_where_they_remain)
pub(crate) fn hits(groups: &Groups, primitive: Primitive, vertices: &[Vertex], mut hit: impl FnMut(u32)) {
    let window = Window::new(&groups.viewport, 0);
    let mut at = |corner: &Corner| {
        let [_, _, z] = Window::divide(corner.clip);
        hit(super::recorded(window.depth(z)));
    };
    let culling = groups.enables.has(Cap::CullFace);
    let area = |corners: Corners, at: &mut dyn FnMut(&Corner)| {
        if shown(&groups.polygon, culling, &corners).is_some() {
            cut(&corners).corners.iter().for_each(at);
        }
    };
    pieces(primitive, vertices, |piece| match piece {
        Piece::Point(vertex) => Some(&vertex.corner).filter(|corner| corner.seen()).into_iter().for_each(&mut at),
        Piece::Line { ends, .. } => within_planes(ends.map(|vertex| vertex.corner)).and_then(within_view).iter().flatten().for_each(&mut at),
        Piece::Triangle(corners) => area(corners.iter().map(|vertex| vertex.corner).collect(), &mut at),
        Piece::Banded(corners) => area(corners.iter().map(|vertex| vertex.corner).collect(), &mut at),
        Piece::Quad(corners) => area(corners.iter().map(|vertex| vertex.corner).collect(), &mut at),
        Piece::Polygon(corners) => area(corners.iter().map(|vertex| vertex.corner).collect(), &mut at),
    });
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
