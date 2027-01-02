//! 形のつなぎ方を、点・線・多角形に分ける。描くものと、選択の当たりを調べるものが同じ分け方を使う。

use crate::names::Primitive;
use crate::shape::camera::Vertex;
use crate::shape::corner::Corner;

/// 線が、前の線につながるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Run {
    /// 前の線と離れた一本 (GL_LINES)。
    Apart,
    /// つながった線の初めの一本。
    First,
    /// 前の線の続き。
    Next,
}

/// 分けた形を受け取るもの。
pub(crate) trait Pieces {
    /// 点。
    fn on_point(&mut self, vertex: &Vertex);
    /// 線。
    fn on_line(&mut self, ends: [Corner; 2], run: Run);
    /// 三角形。
    fn on_triangle(&mut self, corners: &[Vertex; 3]);
    /// 四角形の帯の一つ。
    fn on_banded(&mut self, corners: &[Vertex; 4]);
    /// 四角形 (GL_QUADS) の一つ。
    fn on_quad(&mut self, corners: &[Vertex; 4]);
    /// 多角形 (GL_POLYGON)。
    fn on_polygon(&mut self, corners: &[Vertex]);
}

/// 形 `primitive` の頂点 `vertices` を分けて、順に `take` へ渡す。
///
/// # 契約
/// - 後: 仕様の並びの順。足りない頂点の形は無い @test(pieces_join_the_vertices) @test(sake-gl shape::tests::shapes_join_their_vertices)
pub(crate) fn pieces(primitive: Primitive, vertices: &[Vertex], take: &mut impl Pieces) {
    match primitive {
        Primitive::Points => {
            for vertex in vertices {
                take.on_point(vertex);
            }
        }
        Primitive::Lines | Primitive::LineStrip | Primitive::LineLoop => lines(primitive, vertices, take),
        Primitive::Triangles | Primitive::TriangleStrip | Primitive::TriangleFan => triangles(primitive, vertices, take),
        Primitive::Quads => {
            for corners in vertices.as_chunks::<4>().0 {
                take.on_quad(corners);
            }
        }
        Primitive::QuadStrip => banded(vertices, take),
        Primitive::Polygon => {
            if vertices.len() >= 3 {
                take.on_polygon(vertices);
            }
        }
    }
}

/// 線の形 (GL_LINES・GL_LINE_STRIP・GL_LINE_LOOP)。
fn lines(primitive: Primitive, vertices: &[Vertex], take: &mut impl Pieces) {
    if primitive == Primitive::Lines {
        for [from, to] in vertices.as_chunks::<2>().0 {
            take.on_line([from.corner, to.corner], Run::Apart);
        }
        return;
    }
    let mut run = Run::First;
    for [from, to] in vertices.array_windows::<2>() {
        take.on_line([from.corner, to.corner], run);
        run = Run::Next;
    }
    // GL_LINE_LOOP は終わりから初めへの線を足す。
    if primitive == Primitive::LineLoop
        && vertices.len() >= 2
        && let (Some(last), Some(first)) = (vertices.last(), vertices.first())
    {
        take.on_line([last.corner, first.corner], run);
    }
}

/// 三角形の形 (GL_TRIANGLES・GL_TRIANGLE_STRIP・GL_TRIANGLE_FAN)。
fn triangles(primitive: Primitive, vertices: &[Vertex], take: &mut impl Pieces) {
    if primitive == Primitive::Triangles {
        for corners in vertices.as_chunks::<3>().0 {
            take.on_triangle(corners);
        }
    } else if primitive == Primitive::TriangleStrip {
        let mut turned = false;
        for [a, b, c] in vertices.array_windows::<3>() {
            // 帯の奇数番の三角形は、初めの二つを入れ替えて回る向きを揃える。
            let (first, second) = if turned { (b, a) } else { (a, b) };
            take.on_triangle(&[*first, *second, *c]);
            turned = !turned;
        }
    } else if let Some((first, rest)) = vertices.split_first() {
        for [b, c] in rest.array_windows::<2>() {
            take.on_triangle(&[*first, *b, *c]);
        }
    }
}

/// 四角形の帯。四角形は二つの頂点ごとに始まる。
fn banded(vertices: &[Vertex], take: &mut impl Pieces) {
    let mut starts = true;
    for [a, b, c, d] in vertices.array_windows::<4>() {
        if starts {
            take.on_banded(&[*a, *b, *d, *c]);
        }
        starts = !starts;
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Pieces, Run, pieces};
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

    /// 三角形・線・点に分けたときの数。
    #[derive(Default)]
    struct Counts(usize);

    impl Pieces for Counts {
        fn on_point(&mut self, _: &Vertex) {
            self.0 = self.0.saturating_add(1);
        }

        fn on_line(&mut self, _: [Corner; 2], _: Run) {
            self.0 = self.0.saturating_add(1);
        }

        fn on_triangle(&mut self, _: &[Vertex; 3]) {
            self.0 = self.0.saturating_add(1);
        }

        fn on_banded(&mut self, _: &[Vertex; 4]) {
            self.0 = self.0.saturating_add(2);
        }

        fn on_quad(&mut self, _: &[Vertex; 4]) {
            self.0 = self.0.saturating_add(2);
        }

        fn on_polygon(&mut self, corners: &[Vertex]) {
            self.0 = self.0.saturating_add(corners.len().saturating_sub(2));
        }
    }

    proptest! {
        /// 分けた数は、三角形に分ける別の道 ([`parts`]) の数と合う。
        #[test]
        fn pieces_join_the_vertices(count in 0u16..40) {
            use Primitive as P;
            for primitive in [P::Points, P::Lines, P::LineStrip, P::LineLoop, P::Triangles, P::TriangleStrip, P::TriangleFan, P::Quads, P::QuadStrip, P::Polygon] {
                let vertices = numbered(count);
                let mut counts = Counts::default();
                pieces(primitive, &vertices, &mut counts);
                let counted = parts(primitive, vertices.len()).into_iter().filter(|part| matches!(part, Part::Point(_) | Part::Line { .. } | Part::Triangle { .. })).count();
                prop_assert_eq!(counts.0, counted);
            }
        }
    }
}
