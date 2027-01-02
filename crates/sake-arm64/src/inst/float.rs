//! 浮動小数点の命令の型。一つの値の命令は、要素の数が 1 の同じ命令として表す。

use sake_isa::QuietNan;

use super::Cond;
use super::vector::{Second, ZeroTest};
use crate::fp::{Extreme, Fixed, Precision, Rounding};
use crate::state::{Gpr, Nzcv, Vreg};

/// 要素ごとの浮動小数点の演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloatOp {
    /// 和。
    Add,
    /// 差。
    Sub,
    /// 積。
    Mul,
    /// 積の符号を変えた値。
    MulNegate,
    /// 積。ただし 0 と無限大の積は 2。
    MulExtended,
    /// 商。
    Div,
    /// 大小の選択。
    Extreme(Extreme),
    /// 元の値に積を足す。
    MulAdd,
    /// 元の値から積を引く。
    MulSub,
    /// 差の絶対値。
    Difference,
    /// 逆数のニュートン法の一段。
    ReciprocalStep,
    /// 平方根の逆数のニュートン法の一段。
    RootStep,
    /// 等しければ全て 1。
    Equal,
    /// 大きければ全て 1。
    Greater,
    /// 大きいか等しければ全て 1。
    GreaterEqual,
    /// 絶対値が大きければ全て 1。
    AbsGreater,
    /// 絶対値が大きいか等しければ全て 1。
    AbsGreaterEqual,
}

/// 一つの要素だけで決まる浮動小数点の演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloatUnary {
    /// そのまま。
    Move,
    /// 絶対値。
    Abs,
    /// 符号の反転。
    Neg,
    /// 平方根。
    Root,
    /// 整数の値へ丸める。
    Round {
        /// 丸め方。無ければ FPCR が決める。
        rounding: Option<Rounding>,
        /// 変わったら不正確の例外を起こすか。
        exact: bool,
    },
    /// 逆数の見積もり。
    Reciprocal,
    /// 平方根の逆数の見積もり。
    ReciprocalRoot,
    /// 逆数の指数の見積もり。
    ReciprocalExponent,
    /// 0 と比べて、成り立てば全て 1。
    Compare(ZeroTest),
    /// 同じ幅の固定小数点へ。
    ToFixed(Fixed, Rounding),
    /// 同じ幅の固定小数点から。
    FromFixed(Fixed),
}

/// 浮動小数点の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Float {
    /// 要素ごとの演算。
    Lanes {
        /// 演算。
        op: FloatOp,
        /// 形式。
        precision: Precision,
        /// 要素の数。
        count: u32,
        /// 書き込み先。
        rd: Vreg,
        /// 一つ目。
        rn: Vreg,
        /// 二つ目。
        rm: Second,
    },
    /// 二つをつないだ並びの、隣どうしの演算。
    Pairs {
        /// 演算。
        op: FloatOp,
        /// 形式。
        precision: Precision,
        /// 要素の数。
        count: u32,
        /// 書き込み先。
        rd: Vreg,
        /// 一つ目。
        rn: Vreg,
        /// 二つ目。
        rm: Vreg,
    },
    /// 全ての要素を、隣どうしから順に一つにまとめる演算。
    Across {
        /// 演算。
        op: FloatOp,
        /// 形式。
        precision: Precision,
        /// 元の要素の数 (2 か 4)。
        count: u32,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Vreg,
    },
    /// 一度だけ丸める積和 `±ra ± rn × rm` (FMADD など)。
    Fused {
        /// 形式。
        precision: Precision,
        /// 積の符号を変えるか。
        negate_product: bool,
        /// 足す値の符号を変えるか。
        negate_addend: bool,
        /// 書き込み先。
        rd: Vreg,
        /// 掛ける値。
        rn: Vreg,
        /// 掛ける値。
        rm: Vreg,
        /// 足す値。
        ra: Vreg,
    },
    /// 一つの要素だけで決まる演算。
    Unary {
        /// 演算。
        op: FloatUnary,
        /// 形式。
        precision: Precision,
        /// 要素の数。
        count: u32,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Vreg,
    },
    /// 精度を変える (FCVT・FCVTL・FCVTN・FCVTXN)。
    Convert {
        /// 元の形式。
        from: Precision,
        /// 結果の形式。
        to: Precision,
        /// 丸め方。無ければ FPCR が決める。
        rounding: Option<Rounding>,
        /// 要素の数。
        count: u32,
        /// 狭い側のレジスタの上半分を使うか。
        high: bool,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Vreg,
    },
    /// 比べてフラグを決める (FCMP・FCMPE)。
    Compare {
        /// 形式。
        precision: Precision,
        /// 静かな NaN でも無効な演算の例外を起こすか。
        quiet: QuietNan,
        /// 一つ目。
        rn: Vreg,
        /// 二つ目。無ければ 0。
        rm: Option<Vreg>,
    },
    /// 条件が成り立てば比べたフラグ、でなければ `otherwise` にする (FCCMP・FCCMPE)。
    ConditionalCompare {
        /// 形式。
        precision: Precision,
        /// 静かな NaN でも無効な演算の例外を起こすか。
        quiet: QuietNan,
        /// 条件。
        cond: Cond,
        /// 一つ目。
        rn: Vreg,
        /// 二つ目。
        rm: Vreg,
        /// 条件が成り立たないときのフラグ。
        otherwise: Nzcv,
    },
    /// 条件で二つから選ぶ (FCSEL)。
    Select {
        /// 形式。
        precision: Precision,
        /// 条件。
        cond: Cond,
        /// 書き込み先。
        rd: Vreg,
        /// 成り立つときの値。
        rn: Vreg,
        /// 成り立たないときの値。
        rm: Vreg,
    },
    /// 汎用レジスタの整数か固定小数点へ変える。
    ToGpr {
        /// 元の形式。
        precision: Precision,
        /// 結果の形。
        to: Fixed,
        /// 丸め方。
        rounding: Rounding,
        /// 書き込み先。
        rd: Gpr,
        /// 元。
        rn: Vreg,
    },
    /// 汎用レジスタの整数か固定小数点から変える。
    FromGpr {
        /// 結果の形式。
        precision: Precision,
        /// 元の形。
        from: Fixed,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Gpr,
    },
}
