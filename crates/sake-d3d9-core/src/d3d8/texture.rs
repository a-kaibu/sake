//! テクスチャを作る頼みと段の並びの計算: 段の数と形、段の番号、続けて置く位置。

#[cfg(test)]
mod tests;

use super::image::{POOL_DEFAULT, Shape, USAGE_RENDERTARGET, packing};
use super::update::Layout;
use sake_num::{Absent, OrAbsent as _, host_len};

/// D3DUSAGE_DYNAMIC。
pub const USAGE_DYNAMIC: u32 = 0x200;
/// 平らなテクスチャと立方体の一辺の限り (D3DCAPS8 の MaxTextureWidth)。
const EXTENT: u32 = 16384;
/// 立方体の面の数。
const FACES: u32 = 6;

/// 作るテクスチャの頼み。
#[derive(Clone, Copy, Debug)]
pub struct Form {
    /// 種類。
    pub layout: Layout,
    /// 段の数。0 は全て。
    pub levels: u32,
    /// 初めの段の形。
    pub shape: Shape,
}

impl Form {
    /// 作る段の数。
    ///
    /// # 契約
    /// - 拒む: 大きさが 0 か、段が多すぎるか、大きすぎる平らな形か、塊の境に合わない形なら `None`
    /// - 後: 頼んだ数。0 なら 1x1 までの数 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows) @test(sake_d3d9_core::d3d8::texture::tests::levels_end_where_the_longest_side_is_one) @kani(d3d8_level_counts)
    ///
    /// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
    #[must_use]
    pub fn level_count(self) -> Option<u32> {
        let Shape { format, width, height, depth, .. } = self.shape;
        let longest = width.max(height).max(depth);
        let side = packing(format).map(|packing| packing.side).absent(Absent::NotFound, 1);
        let whole = width > 0 && height > 0 && depth > 0 && longest <= EXTENT && width.is_multiple_of(side) && height.is_multiple_of(side);
        let most = u32::BITS.saturating_sub(longest.leading_zeros());
        (whole && self.levels <= most).then_some(if self.levels == 0 { most } else { self.levels })
    }

    /// 全ての段の形。
    ///
    /// # 契約
    /// - 後: 面ごとに、初めの段から辺を半分 (1 まで) にしていった `levels` 段の形 @test(sake_d3d9_core::d3d8::texture::tests::every_face_halves_its_levels) @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
    #[must_use]
    pub fn shapes(self, levels: u32) -> Vec<Shape> {
        let mut shapes = Vec::new();
        for _ in 0..self.layout.faces() {
            for level in 0..levels {
                let half = |side: u32| side.unbounded_shr(level).max(1);
                shapes.push(Shape { width: half(self.shape.width), height: half(self.shape.height), depth: half(self.shape.depth), ..self.shape });
            }
        }
        shapes
    }

    /// 使い道の中の、描く先の桁。
    ///
    /// # 契約
    /// - 後: D3DUSAGE_RENDERTARGET か 0 @test(sake_d3d9_core::d3d8::texture::tests::only_default_textures_without_dynamic_stay_in_the_host)
    ///
    /// 篩型で絞らない: 引数はどの値でも
    #[must_use]
    pub const fn rendered(self) -> u32 {
        self.shape.usage & USAGE_RENDERTARGET
    }

    /// CPU が Lock せず、ホストに置くテクスチャか。
    ///
    /// # 契約
    /// - 後: DEFAULT で動的でない @test(sake_d3d9_core::d3d8::texture::tests::only_default_textures_without_dynamic_stay_in_the_host)
    ///
    /// 篩型で絞らない: 引数はどの値でも
    #[must_use]
    pub const fn is_hosted(self) -> bool {
        self.shape.pool == POOL_DEFAULT && self.shape.usage & USAGE_DYNAMIC == 0
    }
}

impl Layout {
    /// 面の数。
    ///
    /// # 契約
    /// - 後: 立方体は 6、他は 1 @test(sake_d3d9_core::d3d8::texture::tests::a_level_index_counts_face_by_face)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    pub const fn faces(self) -> u32 {
        match self {
            Layout::Cube => FACES,
            Layout::Flat | Layout::Volume => 1,
        }
    }
}

/// 段の並びの形: 種類と面ごとの段の数。
#[derive(Clone, Copy, Debug)]
pub struct Mips {
    /// 種類。
    pub layout: Layout,
    /// 面ごとの段の数。
    pub levels: u32,
}

/// 面と段の番号。
#[derive(Clone, Copy, Debug)]
pub struct Subresource {
    /// 面 (立方体でなければ 0)。
    pub face: u32,
    /// 段。
    pub level: u32,
}

impl Mips {
    /// 面ごとに続けて並べた段の中の番号。
    ///
    /// # 契約
    /// - 拒む: 無い面か段なら `None`
    /// - 後: 面の番号と段の数の積に段を足した番号 @test(sake_d3d9_core::d3d8::texture::tests::a_level_index_counts_face_by_face)
    ///
    /// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
    #[must_use]
    pub fn index(self, Subresource { face, level }: Subresource) -> Option<usize> {
        (face < self.layout.faces() && level < self.levels).then(|| host_len(face.saturating_mul(self.levels).saturating_add(level)))
    }
}

/// 段を続けて置くときの位置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offsets {
    /// 段ごとの先頭からの位置。
    pub each: Vec<u32>,
    /// 全てのバイト数。
    pub total: u32,
}

impl Offsets {
    /// 形 `shapes` の段を隙間なく続けて置く位置。
    ///
    /// # 契約
    /// - 拒む: 並びの無い形式か、全体が 32 ビットに収まらなければ `None`
    /// - 後: 前の段までのバイト数の和 @test(sake_d3d9_core::d3d8::texture::tests::levels_are_placed_back_to_back)
    ///
    /// 篩型で絞らない: どの形でも
    #[must_use]
    pub fn of(shapes: &[Shape]) -> Option<Self> {
        let mut each = Vec::with_capacity(shapes.len());
        let mut total: u32 = 0;
        for shape in shapes {
            each.push(total);
            total = total.checked_add(shape.bytes()?)?;
        }
        Some(Offsets { each, total })
    }

    /// 番地 `base` から置いたときの段ごとの番地。
    ///
    /// # 契約
    /// - 後: 位置を `base` に足した番地。32 ビットに収まらない段は `None` @test(sake_d3d9_core::d3d8::texture::tests::levels_are_placed_back_to_back)
    ///
    /// 篩型で絞らない: 番地はどの値でも
    pub fn at(&self, base: u32) -> impl Iterator<Item = Option<u32>> {
        self.each.iter().map(move |offset| base.checked_add(*offset))
    }
}
