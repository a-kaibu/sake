//! VEX の接頭辞を持つ SIMD の命令 (AVX・AVX2)。128 ビットの形は結果のレジスタの上の 128 ビットを 0 にし、
//! 256 ビットの形は 128 ビットずつの欄に同じ演算を当てる。

pub use sake_cpu::decode::sse::Lanewise;
pub use sake_cpu::inst::sse::{Float, Lane, Lanes, Shift, Shuffle, Way};

use sake_cpu::ieee::Size;

use crate::inst::sse::Xmm;
use crate::inst::{MemRef, Place};
use crate::state::{Reg, Width, XmmReg};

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
    /// 浮動小数点の演算 (VADDPS など)。スカラーの形は `first` の上の欄を残し、長さは 128 ビット。
    Float {
        /// 演算。
        op: Float,
        /// 欄の並び。
        lanes: Lanes,
        /// 長さ。
        length: Length,
        /// 結果。
        dst: XmmReg,
        /// 一つ目のオペランド。
        first: XmmReg,
        /// 二つ目のオペランド。
        src: Xmm,
    },
    /// VPSHUFD・VPSHUFHW・VPSHUFLW: 半分ごとに同じ順で並べ替える。
    Shuffle {
        /// 並べ替えの形。
        kind: Shuffle,
        /// 順 (即値)。
        order: u8,
        /// 長さ。
        length: Length,
        /// 結果。
        dst: XmmReg,
        /// 読むオペランド。
        src: Xmm,
    },
    /// 即値の数の欄ごとのシフト (VPSLLD など)。
    ShiftImmediate {
        /// 向き。
        op: Shift,
        /// 欄の幅。
        lane: Lane,
        /// 長さ。
        length: Length,
        /// 結果 (VEX.vvvv)。
        dst: XmmReg,
        /// 読むレジスタ。
        src: XmmReg,
        /// 数。
        count: u8,
    },
    /// VPSLLDQ・VPSRLDQ: 半分ごとにバイト単位でずらす。
    ShiftBytes {
        /// 左へずらす。
        left: bool,
        /// 長さ。
        length: Length,
        /// 結果 (VEX.vvvv)。
        dst: XmmReg,
        /// 読むレジスタ。
        src: XmmReg,
        /// バイト数 (16 以上は全て 0)。
        count: u8,
    },
    /// VMOVD・VMOVQ xmm, r/m (上を 0)。
    FromInt {
        /// 幅 (32 か 64)。
        width: Width,
        /// 書くレジスタ。
        dst: XmmReg,
        /// 読む場所。
        src: Place,
    },
    /// VMOVD・VMOVQ r/m, xmm。
    ToInt {
        /// 幅 (32 か 64)。
        width: Width,
        /// 書く場所。
        dst: Place,
        /// 読むレジスタ。
        src: XmmReg,
    },
    /// VMOVQ: 下の 64 ビット。レジスタへは上を 0。
    MoveQuad {
        /// 向き (`reg` へ読むか、`other` へ書くか)。
        way: Way,
        /// ModRM の reg のレジスタ。
        reg: XmmReg,
        /// ModRM の r/m。
        other: Xmm,
    },
    /// VMOVSS・VMOVSD: メモリとの間は最下位の欄だけ。
    MoveScalarMemory {
        /// 欄の大きさ。
        size: Size,
        /// 向き。
        way: Way,
        /// ModRM の reg のレジスタ。
        reg: XmmReg,
        /// メモリ。
        mem: MemRef,
    },
    /// VMOVSS・VMOVSD のレジスタの間の形: `low` の最下位の欄と `first` の上の欄。
    MoveScalar {
        /// 欄の大きさ。
        size: Size,
        /// 結果。
        dst: XmmReg,
        /// 上の欄を取るレジスタ。
        first: XmmReg,
        /// 最下位の欄を取るレジスタ。
        low: XmmReg,
    },
    /// VMOVMSKPS・VMOVMSKPD・VPMOVMSKB: 欄の最上位のビットを汎用レジスタへ。
    MoveMask {
        /// 欄の幅。
        lane: Lane,
        /// 長さ。
        length: Length,
        /// 書くレジスタ。
        dst: Reg,
        /// 読むレジスタ。
        src: XmmReg,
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
            Avx::Move { other: operand, .. }
            | Avx::Lanewise { src: operand, .. }
            | Avx::Float { src: operand, .. }
            | Avx::Shuffle { src: operand, .. }
            | Avx::MoveQuad { other: operand, .. } => match operand {
                Xmm::Mem(mem) => Some(mem),
                Xmm::Reg(_) => None,
            },
            Avx::FromInt { src: place, .. } | Avx::ToInt { dst: place, .. } => match place {
                Place::Mem(mem) => Some(mem),
                Place::Reg(_) => None,
            },
            Avx::MoveScalarMemory { mem, .. } => Some(mem),
            Avx::ShiftImmediate { .. } | Avx::ShiftBytes { .. } | Avx::MoveScalar { .. } | Avx::MoveMask { .. } | Avx::ZeroUpper | Avx::ZeroAll => None,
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
