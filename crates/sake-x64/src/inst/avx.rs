//! VEX の接頭辞を持つ SIMD の命令 (AVX・AVX2)。128 ビットの形は結果のレジスタの上の 128 ビットを 0 にし、
//! 256 ビットの形は 128 ビットずつの欄に同じ演算を当てる。

pub use sake_cpu::decode::sse::Lanewise;
pub use sake_cpu::inst::sse::Way;

use crate::inst::sse::Xmm;
use crate::inst::MemRef;
use crate::state::XmmReg;

/// ベクトルの長さ (VEX.L)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Length {
    /// 128 ビット (XMM レジスタ)。
    Xmm,
    /// 256 ビット (YMM レジスタ)。
    Ymm,
}

impl Length {
    /// メモリのオペランドのバイト数。
    ///
    /// # 契約
    /// - 後: 128 ビットなら 16、256 ビットなら 32 @test(lengths_are_the_operand_sizes)
    #[must_use]
    pub const fn bytes(self) -> u8 {
        match self {
            Length::Xmm => 16,
            Length::Ymm => 32,
        }
    }
}

/// VEX の接頭辞を持つ SIMD の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Avx {
    /// VMOVUPS・VMOVUPD・VMOVAPS・VMOVAPD・VMOVDQU・VMOVDQA。
    Move {
        /// メモリの番地が長さのバイト数の倍数でなければ #GP。
        aligned: bool,
        /// 向き (`reg` へ読むか、`other` へ書くか)。
        way: Way,
        /// 長さ。
        length: Length,
        /// ModRM の reg のレジスタ。
        reg: XmmReg,
        /// ModRM の r/m。
        other: Xmm,
    },
    /// 欄ごとの整数の演算。結果は `dst`、一つ目は VEX.vvvv の `first`。シフトの数は `src` の下の 64 ビット。
    Lanewise {
        /// 演算。
        op: Lanewise,
        /// 長さ。
        length: Length,
        /// 結果。
        dst: XmmReg,
        /// 一つ目のオペランド。
        first: XmmReg,
        /// 二つ目のオペランド。
        src: Xmm,
    },
    /// VZEROUPPER: 全てのレジスタの上の 128 ビットを 0 にする。
    ZeroUpper,
    /// VZEROALL: 全てのレジスタを 0 にする。
    ZeroAll,
}

impl Avx {
    /// メモリのオペランド。
    ///
    /// # 契約
    /// - 後: 読み書きするメモリがあればその番地 @test(random_instructions_match_the_cpu)
    #[must_use]
    pub const fn memory(self) -> Option<MemRef> {
        match self {
            Avx::Move { other: operand, .. } | Avx::Lanewise { src: operand, .. } => match operand {
                Xmm::Mem(mem) => Some(mem),
                Xmm::Reg(_) => None,
            },
            Avx::ZeroUpper | Avx::ZeroAll => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Length;

    #[test]
    fn lengths_are_the_operand_sizes() {
        assert_eq!((Length::Xmm.bytes(), Length::Ymm.bytes()), (16, 32));
    }
}
