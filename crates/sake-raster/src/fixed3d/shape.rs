//! 描く形 (D3DPRIMITIVETYPE) の、頂点の数と組み方。
//!
//! 節: D3D9.DRAW.ASSEMBLY (帯の奇数番目は後ろの二つを入れ替え、扇は一つ目の頂点を最後に置く)。

/// 一回の描画の三角形。少ないうちはヒープに置かない。
pub(super) type Faces = smallvec::SmallVec<[[usize; 3]; 8]>;

/// 描く形 (D3DPRIMITIVETYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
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
    #[must_use]
    pub const fn of(code: u32) -> Option<Self> {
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
    #[must_use]
    pub const fn vertices(self, count: u32) -> u32 {
        match self {
            Shape::Points => count,
            Shape::Lines => count.saturating_mul(2),
            Shape::LineStrip => count.saturating_add(1),
            Shape::Triangles => count.saturating_mul(3),
            Shape::Strip | Shape::Fan => count.saturating_add(2),
        }
    }

    /// 番号の並び `order` の点。
    ///
    /// # 契約
    /// - 後: 点の形なら並びの全て、他は空 @kani(fixed3d_pieces)
    pub(super) const fn points(self, order: &[usize]) -> &[usize] {
        match self {
            Shape::Points => order,
            Shape::Lines | Shape::LineStrip | Shape::Triangles | Shape::Strip | Shape::Fan => &[],
        }
    }

    /// 番号の並び `order` の線の両端。
    ///
    /// # 契約
    /// - 後: 線の形なら二つずつか隣どうし、他は空 @kani(fixed3d_pieces)
    pub(super) fn edges(self, order: &[usize]) -> Vec<[usize; 2]> {
        match self {
            Shape::Lines => order.as_chunks::<2>().0.to_vec(),
            Shape::LineStrip => order.array_windows::<2>().copied().collect(),
            Shape::Points | Shape::Triangles | Shape::Strip | Shape::Fan => Vec::new(),
        }
    }

    /// 番号の並び `order` の三角形の頂点。
    ///
    /// # 契約
    /// - 後: 帯は一つおきに後の二つを入れ替え、扇は初めの頂点を最後に置く。三角形の形でなければ空 @kani(fixed3d_pieces)
    pub(super) fn faces(self, order: &[usize]) -> Faces {
        match self {
            Shape::Triangles => Faces::from_slice(order.as_chunks::<3>().0),
            Shape::Strip => {
                let turns = [false, true].into_iter().cycle();
                order.array_windows::<3>().zip(turns).map(|([a, b, c], odd)| if odd { [*a, *c, *b] } else { [*a, *b, *c] }).collect()
            }
            Shape::Fan => {
                let (hub, rim) = order.split_at(order.len().min(1));
                hub.iter().flat_map(|hub| rim.array_windows::<2>().map(|[a, b]| [*a, *b, *hub])).collect()
            }
            Shape::Points | Shape::Lines | Shape::LineStrip => Faces::new(),
        }
    }
}
