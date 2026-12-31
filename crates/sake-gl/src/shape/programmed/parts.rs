//! 形を三角形・線・点に分ける。

use crate::names::Primitive;

/// 分けた一つ。番号は頂点の並びの中のもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::shape) enum Part {
    /// 点。
    Point(usize),
    /// 線。
    Line {
        /// 両端。
        ends: [usize; 2],
        /// 破線を始めから数える。
        fresh: bool,
    },
    /// 三角形。
    Triangle {
        /// 角。
        corners: [usize; 3],
        /// 角から次の角への辺が、元の形の辺か。
        boundary: [bool; 3],
    },
}

impl Part {
    /// 形 `primitive` のこの一つの、平らな色を決める頂点 (仕様の表)。多角形は初めの頂点、他は元の形の最後の頂点。
    ///
    /// # 契約
    /// - 後: この一つの角か、同じ四角形の角 @test(parts_name_only_given_vertices)
    pub(in crate::shape) fn provoking(self, primitive: Primitive) -> usize {
        match self {
            Part::Point(at) => at,
            Part::Line { ends: [_, to], .. } => to,
            Part::Triangle { corners: [first, second, third], .. } => match primitive {
                Primitive::Polygon => first,
                // 四角形の四番目の頂点は、番号の一番大きいもの。
                Primitive::Quads => (first / 4).saturating_mul(4).saturating_add(3),
                // 帯の四角形の四番目は、`2i + 3`。
                Primitive::QuadStrip => (first / 2).saturating_mul(2).saturating_add(3),
                Primitive::Points | Primitive::Lines | Primitive::LineStrip | Primitive::LineLoop | Primitive::Triangles | Primitive::TriangleStrip | Primitive::TriangleFan => first.max(second).max(third),
            },
        }
    }
}

/// 四つの頂点 `a` `b` `c` `d` を回る四角形の、二つの三角形。
const fn halves([a, b, c, d]: [usize; 4]) -> [Part; 2] {
    [Part::Triangle { corners: [a, b, c], boundary: [true, true, false] }, Part::Triangle { corners: [a, c, d], boundary: [false, true, true] }]
}

/// 三角形の全ての辺が形の辺。
const fn whole(corners: [usize; 3]) -> Part {
    Part::Triangle { corners, boundary: [true; 3] }
}

/// 四角形 (GL_QUADS) の二つの三角形。互換パックは、二つ目と四つ目の頂点を結ぶ対角線で分ける (guest/gl2fixed.golden)。
const fn quad([a, b, c, d]: [usize; 4]) -> [Part; 2] {
    [Part::Triangle { corners: [a, b, d], boundary: [true, false, true] }, Part::Triangle { corners: [b, c, d], boundary: [true, true, false] }]
}

/// `count` 個の頂点の形 `primitive` の分け方。
///
/// # 契約
/// - 後: 仕様の並びの順。番号は `count` より小さく、足りない頂点の形は無い。多角形と四角形の中の対角線は辺でない @test(parts_name_only_given_vertices)
pub(in crate::shape) fn parts(primitive: Primitive, count: usize) -> Vec<Part> {
    let line = |from: usize, to: usize, fresh: bool| Part::Line { ends: [from, to], fresh };
    let next = |at: usize| at.saturating_add(1);
    let after = |at: usize| at.saturating_add(2);
    match primitive {
        Primitive::Points => (0..count).map(Part::Point).collect(),
        Primitive::Lines => (0..count / 2).map(|pair| pair.saturating_mul(2)).map(|at| line(at, next(at), true)).collect(),
        Primitive::LineStrip => (0..count.saturating_sub(1)).map(|at| line(at, next(at), at == 0)).collect(),
        Primitive::LineLoop if count >= 2 => (0..count).map(|at| line(at, if next(at) == count { 0 } else { next(at) }, at == 0)).collect(),
        Primitive::LineLoop => Vec::new(),
        Primitive::Triangles => (0..count / 3).map(|triple| triple.saturating_mul(3)).map(|at| whole([at, next(at), after(at)])).collect(),
        Primitive::TriangleStrip => (0..count.saturating_sub(2)).map(|at| whole(if at % 2 == 0 { [at, next(at), after(at)] } else { [next(at), at, after(at)] })).collect(),
        Primitive::TriangleFan => (1..count.saturating_sub(1)).map(|at| whole([0, at, next(at)])).collect(),
        Primitive::Quads => (0..count / 4).map(|quad| quad.saturating_mul(4)).flat_map(|at| quad([at, next(at), after(at), after(next(at))])).collect(),
        Primitive::QuadStrip => (0..count.saturating_sub(2) / 2).map(|quad| quad.saturating_mul(2)).flat_map(|at| halves([at, next(at), after(next(at)), after(at)])).collect(),
        Primitive::Polygon => {
            let last = count.saturating_sub(2);
            (1..count.saturating_sub(1)).map(|at| Part::Triangle { corners: [0, at, next(at)], boundary: [at == 1, true, at == last] }).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Part, parts};
    use crate::names::Primitive;

    proptest! {
        #[test]
        fn parts_name_only_given_vertices(count in 0usize..40) {
            use Primitive as P;
            for primitive in [P::Points, P::Lines, P::LineStrip, P::LineLoop, P::Triangles, P::TriangleStrip, P::TriangleFan, P::Quads, P::QuadStrip, P::Polygon] {
                let made = parts(primitive, count);
                for part in &made {
                    let named: &[usize] = match part {
                        Part::Point(at) => core::slice::from_ref(at),
                        Part::Line { ends, .. } => ends,
                        Part::Triangle { corners, .. } => corners,
                    };
                    prop_assert!(part.provoking(primitive) < count);
                    prop_assert!(named.iter().all(|at| *at < count));
                }
                if primitive == P::Polygon && count >= 3 {
                    // 形の辺は頂点の数だけ。
                    let outer: usize = made.iter().map(|part| if let Part::Triangle { boundary, .. } = part { boundary.iter().filter(|outer| **outer).count() } else { 0 }).sum();
                    prop_assert_eq!(outer, count);
                }
            }
        }
    }
}
