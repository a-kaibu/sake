//! 形のつなぎ方を、点・線・多角形に分ける。描くものと、選択の当たりを調べるものが同じ分け方を使う。

use crate::names::Primitive;
use crate::shape::camera::Vertex;

/// 分けた一つ。
#[derive(Debug)]
pub(crate) enum Piece<'a> {
    /// 点。
    Point(&'a Vertex),
    /// 線。
    Line {
        /// 両端。
        ends: [&'a Vertex; 2],
        /// 破線を始めから数えるか。
        fresh: bool,
        /// 前の線と離れているか (GL_LINES の一本)。
        apart: bool,
    },
    /// 三角形。
    Triangle([&'a Vertex; 3]),
    /// 四角形の帯の一つ。
    Banded([&'a Vertex; 4]),
    /// 四角形 (GL_QUADS) の一つ。
    Quad(&'a [Vertex; 4]),
    /// 多角形 (GL_POLYGON)。
    Polygon(&'a [Vertex]),
}

/// 形 `primitive` の頂点 `vertices` を分けて、順に `take` へ渡す。
///
/// # 契約
/// - 後: 仕様の並びの順。足りない頂点の形は無い @test(pieces_join_the_vertices) @test(sake-gl shape::tests::shapes_join_their_vertices)
pub(crate) fn pieces<'a>(primitive: Primitive, vertices: &'a [Vertex], mut take: impl FnMut(Piece<'a>)) {
    let line = |ends: [&'a Vertex; 2], fresh: bool| Piece::Line { ends, fresh, apart: false };
    match primitive {
        Primitive::Points => vertices.iter().for_each(|vertex| take(Piece::Point(vertex))),
        Primitive::Lines => {
            for [from, to] in vertices.as_chunks::<2>().0 {
                take(Piece::Line { ends: [from, to], fresh: true, apart: true });
            }
        }
        Primitive::LineStrip => {
            for (at, (from, to)) in vertices.iter().zip(vertices.iter().skip(1)).enumerate() {
                take(line([from, to], at == 0));
            }
        }
        Primitive::LineLoop if vertices.len() >= 2 => {
            for (at, (from, to)) in vertices.iter().zip(vertices.iter().cycle().skip(1)).enumerate() {
                take(line([from, to], at == 0));
            }
        }
        Primitive::LineLoop => {}
        Primitive::Triangles => vertices.as_chunks::<3>().0.iter().for_each(|corners| take(Piece::Triangle(corners.each_ref()))),
        Primitive::TriangleStrip => {
            for (corners, turned) in vertices.array_windows::<3>().zip([false, true].into_iter().cycle()) {
                let [a, b, c] = corners.each_ref();
                take(Piece::Triangle(if turned { [b, a, c] } else { [a, b, c] }));
            }
        }
        Primitive::TriangleFan => {
            if let Some((first, rest)) = vertices.split_first() {
                for [b, c] in rest.array_windows::<2>() {
                    take(Piece::Triangle([first, b, c]));
                }
            }
        }
        Primitive::Quads => vertices.as_chunks::<4>().0.iter().for_each(|corners| take(Piece::Quad(corners))),
        Primitive::QuadStrip => {
            for [a, b, c, d] in vertices.array_windows::<4>().step_by(2) {
                take(Piece::Banded([a, b, d, c]));
            }
        }
        Primitive::Polygon => {
            if vertices.len() >= 3 {
                take(Piece::Polygon(vertices));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Piece, pieces};
    use crate::names::Primitive;
    use crate::shape::camera::Vertex;
    use crate::shape::corner::{Corner, PLANES};
    use crate::state::UNITS;
    use crate::shape::programmed::parts::{Part, parts};

    /// 番号を座標に持つ頂点。
    fn numbered(count: u16) -> Vec<Vertex> {
        let vertex = |at: u16| Vertex { corner: Corner { clip: [f32::from(at), 0.0, 0.0, 1.0], color: [0.0; 4], eye: 0.0, fog: 1.0, coords: [[0.0; 4]; UNITS], inner: [0.0; PLANES], edge: true }, back: None, generic: 0 };
        (0..count).map(vertex).collect()
    }

    proptest! {
        /// 分けた数は、三角形に分ける別の道 ([`parts`]) の数と合う。
        #[test]
        fn pieces_join_the_vertices(count in 0u16..40) {
            use Primitive as P;
            for primitive in [P::Points, P::Lines, P::LineStrip, P::LineLoop, P::Triangles, P::TriangleStrip, P::TriangleFan, P::Quads, P::QuadStrip, P::Polygon] {
                let vertices = numbered(count);
                let (mut halves, mut wholes) = (0usize, 0usize);
                pieces(primitive, &vertices, |piece| match piece {
                    Piece::Point(_) | Piece::Line { .. } | Piece::Triangle(_) => wholes = wholes.saturating_add(1),
                    Piece::Banded(_) | Piece::Quad(_) => halves = halves.saturating_add(2),
                    Piece::Polygon(corners) => halves = halves.saturating_add(corners.len().saturating_sub(2)),
                });
                let counted = parts(primitive, vertices.len()).into_iter().filter(|part| matches!(part, Part::Point(_) | Part::Line { .. } | Part::Triangle { .. })).count();
                prop_assert_eq!(halves.saturating_add(wholes), counted);
            }
        }
    }
}
