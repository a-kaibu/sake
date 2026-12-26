//! ID3DXMatrixStack の深さと容量の規則と、行列を掛ける向き。
//!
//! Windows は 16 個の行列が入る場所で始め、今の段が容量に届く Push で倍の場所へ移す。Pop で場所は縮めない
//! (guest/d3dxstack.golden の番地の動き)。

use crate::address::Stride;
use crate::matrix::{Matrix, multiply};

/// 作ったばかりのスタックの容量 (行列の個数)。
pub const FIRST_CAPACITY: u32 = 16;

/// 単位行列の 16 語。
pub const IDENTITY: [u32; 16] = {
    let (o, i) = (0.0f32.to_bits(), 1.0f32.to_bits());
    [i, o, o, o, o, i, o, o, o, o, i, o, o, o, o, i]
};

/// 一段の行列のバイト数。
pub const ENTRY_BYTES: u32 = 64;

/// 行列の並びの始まりの境。
const ALIGN: u32 = 16;

/// `capacity` 個の行列が境をそろえても入るブロックのバイト数。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 行列の大きさの和に境の分を足したもの @test(a_block_holds_the_aligned_matrices)
///
/// 篩型で絞らない: どの個数でも (収まらなければ拒む)
#[must_use]
pub const fn block_bytes(capacity: u32) -> Option<u32> {
    Stride { base: ALIGN, step: ENTRY_BYTES }.checked(capacity)
}

/// ブロック `block` の中の、行列を並べ始める番地。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: `block` 以上の最も小さい 16 の倍数 @test(a_block_holds_the_aligned_matrices)
///
/// 篩型で絞らない: どの番地でも (収まらなければ拒む)
#[must_use]
pub const fn aligned(block: u32) -> Option<u32> {
    block.checked_next_multiple_of(ALIGN)
}

/// 今の段 (0 が底) と、場所に入る行列の個数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Levels {
    /// 今の段。
    pub depth: u32,
    /// 入る行列の個数。
    pub capacity: u32,
}

impl Default for Levels {
    fn default() -> Self {
        Levels { depth: 0, capacity: FIRST_CAPACITY }
    }
}

impl Levels {
    /// 一段積んだ後。容量が変わったら場所を移す。
    ///
    /// # 契約
    /// - 拒む: 段か倍の容量が 32 ビットで表せなければ `None`
    /// - 後: 段は一つ増え、段は容量より小さい @test(the_stack_grows_by_doubling_and_never_shrinks) @kani(d3dx_stack_levels)
    ///
    /// 篩型で絞らない: どの値でも (表せなければ拒む)
    #[must_use]
    pub fn pushed(self) -> Option<Levels> {
        let depth = self.depth.checked_add(1)?;
        let capacity = if depth < self.capacity { self.capacity } else { self.capacity.checked_mul(2)? };
        Some(Levels { depth, capacity })
    }

    /// 一段降ろした後。底では変わらない。
    ///
    /// # 契約
    /// - 後: 段は一つ減り (底は 0 のまま)、容量は変わらない @test(the_stack_grows_by_doubling_and_never_shrinks) @kani(d3dx_stack_levels)
    ///
    /// 篩型で絞らない: どの値でも (引くだけ)
    #[must_use]
    pub const fn popped(self) -> Levels {
        Levels { depth: self.depth.saturating_sub(1), capacity: self.capacity }
    }
}

/// 掛ける行列を今の行列のどちら側に置くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// `Local` の付かない方法: 今の行列 × 掛ける行列。
    After,
    /// `Local` の付く方法: 掛ける行列 × 今の行列。
    Local,
}

/// 今の行列 `top` に `given` を掛けた行列。
///
/// # 契約
/// - 後: [`Side::After`] は `top × given`、[`Side::Local`] は `given × top` @test(the_local_side_is_the_other_order) @test(sake::guests d3dxstack::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (掛けるだけ)
pub fn composed(top: &Matrix, given: &Matrix, side: Side) -> Matrix {
    match side {
        Side::After => multiply(top, given),
        Side::Local => multiply(given, top),
    }
}

#[cfg(test)]
mod tests;
