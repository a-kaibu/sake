//! オペランドと、整数の演算の種類。

use crate::state::{Gpr, Span};

/// シフトの種類 (命令の中の 2 ビットの番号の順)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift {
    /// 左。
    Lsl,
    /// 論理右。
    Lsr,
    /// 算術右。
    Asr,
    /// 右回し。
    Ror,
}

/// 拡張レジスタのオペランドの広げ方 (命令の中の 3 ビットの番号の順)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extend {
    /// 下位 8 ビットを 0 で広げる。
    Uxtb,
    /// 下位 16 ビットを 0 で広げる。
    Uxth,
    /// 下位 32 ビットを 0 で広げる。
    Uxtw,
    /// 64 ビットのまま。
    Uxtx,
    /// 下位 8 ビットを符号で広げる。
    Sxtb,
    /// 下位 16 ビットを符号で広げる。
    Sxth,
    /// 下位 32 ビットを符号で広げる。
    Sxtw,
    /// 64 ビットのまま。
    Sxtx,
}

/// 条件 (命令の中の 4 ビットの番号の順。14 と 15 はどちらも常に成り立つ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cond {
    /// 等しい。
    Eq,
    /// 等しくない。
    Ne,
    /// 符号なしで大きいか等しい (C が 1)。
    Hs,
    /// 符号なしで小さい。
    Lo,
    /// 負。
    Mi,
    /// 負でない。
    Pl,
    /// 桁あふれした。
    Vs,
    /// 桁あふれしない。
    Vc,
    /// 符号なしで大きい。
    Hi,
    /// 符号なしで小さいか等しい。
    Ls,
    /// 符号つきで大きいか等しい。
    Ge,
    /// 符号つきで小さい。
    Lt,
    /// 符号つきで大きい。
    Gt,
    /// 符号つきで小さいか等しい。
    Le,
    /// 常に成り立つ。
    Always,
}

/// メモリか CRC の一つの要素の大きさ (命令の中の 2 ビットの番号の順)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemSize {
    /// 1 バイト。
    B1,
    /// 2 バイト。
    B2,
    /// 4 バイト。
    B4,
    /// 8 バイト。
    B8,
}

impl MemSize {
    /// 触れる大きさ。
    ///
    /// # 契約
    /// - 後: 同じバイト数の [`Span`] @test(sake-arm64::arm64 oracle::every_recorded_case_matches_the_model_of_arm)
    #[must_use]
    pub const fn span(self) -> Span {
        match self {
            MemSize::B1 => Span::B1,
            MemSize::B2 => Span::B2,
            MemSize::B4 => Span::B4,
            MemSize::B8 => Span::B8,
        }
    }
}

/// CRC-32 の多項式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrcPoly {
    /// CRC32 (0x04C11DB7)。
    Ieee,
    /// CRC32C (0x1EDC6F41)。
    Castagnoli,
}

/// 足し算か引き算か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddSub {
    /// 足す。
    Add,
    /// 引く。
    Sub,
}

/// ビットごとの演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Logic {
    /// 積。
    And,
    /// 和。
    Orr,
    /// 排他的和。
    Eor,
}

/// 条件フラグを書くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetFlags {
    /// 変えない。
    Keep,
    /// 結果のフラグを書く。
    Write,
}

/// 二つ目のオペランド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operand {
    /// 即値 (幅に切り詰めた後の値)。
    Imm(u64),
    /// ずらしたレジスタ。
    Shifted {
        /// レジスタ。
        reg: Gpr,
        /// 種類。
        shift: Shift,
        /// 量 (幅のビット数より小さい)。
        amount: u32,
    },
    /// 広げてずらしたレジスタ。
    Extended {
        /// レジスタ。
        reg: Gpr,
        /// 広げ方。
        extend: Extend,
        /// 左へずらす量 (0 から 4)。
        amount: u32,
    },
}

/// 16 ビットの即値の置き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveWide {
    /// 残りを 1 で埋め、即値のビットを反転する (MOVN)。
    Not,
    /// 残りを 0 で埋める (MOVZ)。
    Zero,
    /// 残りを元の値のままにする (MOVK)。
    Keep,
}

/// ビット欄の移動の、欄の外の埋め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldFill {
    /// 欄の符号で上を埋め、下は 0 (SBFM)。
    Sign,
    /// 元の書き込み先の値を残す (BFM)。
    Keep,
    /// 0 で埋める (UBFM)。
    Zero,
}
