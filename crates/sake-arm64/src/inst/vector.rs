//! 要素ごとの整数の命令。

use sake_isa::{Sign, Fraction};
use super::AddSub;
use crate::fp::Precision;
use crate::state::Vreg;

mod ops;

pub use self::ops::{LaneOp, LaneUnary, LongOp, Permute, Saturate, ShiftOp, VectorLogic, ZeroTest};

/// 要素の幅。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    /// 8 ビット。
    B,
    /// 16 ビット。
    H,
    /// 32 ビット。
    S,
    /// 64 ビット。
    D,
}

impl Lane {
    /// 形式 `precision` の要素の幅。
    ///
    /// # 契約
    /// - 後: 半精度なら H、単精度なら S、倍精度なら D @test(lanes_split_and_join_registers)
    #[must_use]
    pub const fn of(precision: Precision) -> Lane {
        match precision {
            Precision::Half => Lane::H,
            Precision::Single => Lane::S,
            Precision::Double => Lane::D,
        }
    }

    /// ビット数。
    ///
    /// # 契約
    /// - 後: 8・16・32・64 のどれか @flux @test(lanes_split_and_join_registers)
    #[flux_rs::spec(fn(Self) -> u32{v: 8 <= v && v <= 64})]
    #[must_use]
    pub const fn bits(self) -> u32 {
        match self {
            Lane::B => 8,
            Lane::H => 16,
            Lane::S => 32,
            Lane::D => 64,
        }
    }

    /// 二倍の幅。D より上は無いので D のまま (解読は、広げる命令に D を渡さない)。
    ///
    /// # 契約
    /// - 後: B なら H、H なら S、S と D なら D @test(lanes_split_and_join_registers)
    #[must_use]
    pub const fn doubled(self) -> Lane {
        match self {
            Lane::B => Lane::H,
            Lane::H => Lane::S,
            Lane::S | Lane::D => Lane::D,
        }
    }
}

/// 結果の要素の幅と数。結果の上の余りは 0 になる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// 要素の幅。
    pub lane: Lane,
    /// 要素の数。
    pub count: u32,
}

/// 二つ目のオペランド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Second {
    /// レジスタの、同じ位置の要素。
    All(Vreg),
    /// レジスタの一つの要素を、全ての位置で使う。
    One(Vreg, u32),
}

/// 要素ごとの整数の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vector {
    /// ビットごとの演算。
    Logic {
        /// 演算。
        op: VectorLogic,
        /// 結果の形。
        shape: Shape,
        /// 書き込み先。
        rd: Vreg,
        /// 一つ目。
        rn: Vreg,
        /// 二つ目。
        rm: Vreg,
    },
    /// 要素ごとの整数の演算。
    Lanes {
        /// 演算。
        op: LaneOp,
        /// 要素を符号つきで読むか。
        sign: Sign,
        /// 結果の形。
        shape: Shape,
        /// 書き込み先。
        rd: Vreg,
        /// 一つ目。
        rn: Vreg,
        /// 二つ目。
        rm: Second,
    },
    /// 二つをつないだ並びの、隣どうしの整数の演算。
    Pairs {
        /// 演算。
        op: LaneOp,
        /// 要素を符号つきで読むか。
        sign: Sign,
        /// 結果の形。
        shape: Shape,
        /// 書き込み先。
        rd: Vreg,
        /// 一つ目。
        rn: Vreg,
        /// 二つ目。
        rm: Vreg,
    },
    /// 全ての要素を一つにまとめる整数の演算。
    Across {
        /// 演算。
        op: LaneOp,
        /// 要素を符号つきで読むか。
        sign: Sign,
        /// 元の形。
        shape: Shape,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Vreg,
    },
    /// 全ての要素の、二倍の幅での和 (SADDLV・UADDLV)。
    AcrossLong {
        /// 要素を符号つきで読むか。
        sign: Sign,
        /// 元の形。
        shape: Shape,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Vreg,
    },
    /// 隣どうしの、二倍の幅での和 (SADDLP・SADALP など)。
    PairsLong {
        /// 要素を符号つきで読むか。
        sign: Sign,
        /// 元の値に足すか。
        accumulate: bool,
        /// 元の形。
        shape: Shape,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Vreg,
    },
    /// 一つの要素だけで決まる整数の演算。
    Unary {
        /// 演算。
        op: LaneUnary,
        /// 結果の形。
        shape: Shape,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Vreg,
    },
    /// 即値だけずらす。
    Shift {
        /// 演算。
        op: ShiftOp,
        /// ずらす量 (右なら 1 から要素の幅、左なら 0 から要素の幅の手前)。
        amount: u32,
        /// 結果の形。
        shape: Shape,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Vreg,
    },
    /// 二倍の幅の要素を右へずらして、狭い要素にする (XTN・SHRN・SQXTN など)。
    Narrow {
        /// 飽和の仕方。無ければ下位を取る。
        saturate: Option<Saturate>,
        /// 丸めるか。
        fraction: Fraction,
        /// ずらす量。
        amount: u32,
        /// 結果の形。
        shape: Shape,
        /// 書き込み先の上半分に書き、下半分を残すか。
        high: bool,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Vreg,
    },
    /// 二倍の幅の和か差の、上半分を取る (ADDHN など)。
    NarrowHigh {
        /// 演算。
        op: AddSub,
        /// 丸めるか。
        fraction: Fraction,
        /// 結果の形。
        shape: Shape,
        /// 書き込み先の上半分に書き、下半分を残すか。
        high: bool,
        /// 書き込み先。
        rd: Vreg,
        /// 一つ目。
        rn: Vreg,
        /// 二つ目。
        rm: Vreg,
    },
    /// 広げて左へずらす (SSHLL・USHLL・SHLL)。
    Widen {
        /// 符号で広げるか。
        sign: Sign,
        /// ずらす量。
        amount: u32,
        /// 元の形。
        shape: Shape,
        /// 元の上半分を使うか。
        high: bool,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Vreg,
    },
    /// 二つの要素から、二倍の幅の要素を作る。
    Long {
        /// 演算。
        op: LongOp,
        /// 要素を符号つきで読むか。
        sign: Sign,
        /// 元の形。
        shape: Shape,
        /// 元の上半分を使うか (二つ目が一つの要素なら、その要素は変わらない)。
        high: bool,
        /// 書き込み先。
        rd: Vreg,
        /// 一つ目。
        rn: Vreg,
        /// 二つ目。
        rm: Second,
    },
    /// 二倍の幅の要素に、広げた要素を足すか引く (SADDW など)。
    Wide {
        /// 演算。
        op: AddSub,
        /// 符号で広げるか。
        sign: Sign,
        /// 二つ目の形。
        shape: Shape,
        /// 二つ目の上半分を使うか。
        high: bool,
        /// 書き込み先。
        rd: Vreg,
        /// 一つ目。
        rn: Vreg,
        /// 二つ目。
        rm: Vreg,
    },
}
