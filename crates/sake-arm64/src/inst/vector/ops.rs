//! 要素ごとの演算の種類。

use sake_isa::{Sign, Fraction};
use super::AddSub;

/// 三つのレジスタのビットごとの演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VectorLogic {
    /// 積 (AND)。
    And,
    /// 反転した相手との積 (BIC)。
    AndNot,
    /// 和 (ORR)。
    Or,
    /// 反転した相手との和 (ORN)。
    OrNot,
    /// 排他的和 (EOR)。
    Xor,
    /// 元の値のビットで二つを選ぶ (BSL)。
    Select,
    /// 相手のビットが 1 の所だけ書く (BIT)。
    InsertTrue,
    /// 相手のビットが 0 の所だけ書く (BIF)。
    InsertFalse,
}

/// 要素ごとの整数の演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaneOp {
    /// 和。
    Add,
    /// 差。
    Sub,
    /// 積の下位。
    Mul,
    /// 元の値に積を足す。
    MulAdd,
    /// 元の値から積を引く。
    MulSub,
    /// 桁上がりの無い積の下位。
    PolyMul,
    /// 和の半分 (`fraction` が `Rounded` なら 1 を足してから)。
    HalvingAdd {
        /// 丸めるか。
        fraction: Fraction,
    },
    /// 差の半分。
    HalvingSub,
    /// 飽和する和。
    SaturatingAdd,
    /// 飽和する差。
    SaturatingSub,
    /// 大きければ全て 1。
    Greater,
    /// 大きいか等しければ全て 1。
    GreaterEqual,
    /// 等しければ全て 1。
    Equal,
    /// 共通の 1 のビットがあれば全て 1。
    Test,
    /// 相手の下位 8 ビット (符号つき) だけ左へずらす。
    Shift {
        /// 右へずらすとき丸めるか。
        fraction: Fraction,
        /// 飽和するか。
        saturate: bool,
    },
    /// 大きい方。
    Max,
    /// 小さい方。
    Min,
    /// 差の絶対値。
    Difference,
    /// 元の値に差の絶対値を足す。
    DifferenceAdd,
    /// 積の二倍の上位。飽和する。
    DoubleMulHigh {
        /// 丸めるか。
        fraction: Fraction,
    },
}

/// 半分の幅の要素から、広い要素を作る演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LongOp {
    /// 和か差。
    AddSub(AddSub),
    /// 差の絶対値。
    Difference,
    /// 元の値に差の絶対値を足す。
    DifferenceAdd,
    /// 積。
    Mul,
    /// 元の値に積を足すか引く。
    MulAccumulate(AddSub),
    /// 積の二倍。飽和する。
    DoubleMul,
    /// 元の値に積の二倍を足すか引く。どちらも飽和する。
    DoubleMulAccumulate(AddSub),
    /// 桁上がりの無い積。
    PolyMul,
}

/// 0 との比べ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZeroTest {
    /// 大きい。
    Greater,
    /// 大きいか等しい。
    GreaterEqual,
    /// 等しい。
    Equal,
    /// 小さいか等しい。
    LessEqual,
    /// 小さい。
    Less,
}

/// 一つの要素だけで決まる整数の演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaneUnary {
    /// 上に続く符号と同じビットの数。
    LeadingSigns,
    /// 上に続く 0 の数。
    LeadingZeros,
    /// 1 のビットの数。
    Ones,
    /// 反転。
    Not,
    /// ビットの並びを逆にする。
    ReverseBits,
    /// 絶対値。
    Abs {
        /// 飽和するか。
        saturate: bool,
    },
    /// 符号の反転。
    Neg {
        /// 飽和するか。
        saturate: bool,
    },
    /// 元の値に、符号の扱いが逆の値を足して飽和する (SUQADD・USQADD)。`sign` は元の値と結果が符号つきか。
    AddMixed {
        /// 元の値と結果が符号つきか。
        sign: Sign,
    },
    /// 0 と比べて、成り立てば全て 1。
    Compare(ZeroTest),
    /// 逆数の見積もり。
    Reciprocal,
    /// 平方根の逆数の見積もり。
    ReciprocalRoot,
}

/// 即値だけずらす演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShiftOp {
    /// 右へ。
    Right {
        /// 符号つきか。
        sign: Sign,
        /// 丸めるか。
        fraction: Fraction,
        /// 元の値に足すか。
        accumulate: bool,
    },
    /// 右へずらして、空いた上のビットは元の値を残す。
    RightInsert,
    /// 左へ。
    Left,
    /// 左へずらして、空いた下のビットは元の値を残す。
    LeftInsert,
    /// 左へずらして飽和する。
    LeftSaturate(Saturate),
}

/// 飽和の符号の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Saturate {
    /// 元の値を符号つきで読むか。
    pub from: Sign,
    /// 結果の範囲が符号つきか。
    pub to: Sign,
}

/// 要素の並べ替え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permute {
    /// 二つを交互に並べる。`high` なら上半分から。
    Zip {
        /// 上半分から取るか。
        high: bool,
    },
    /// 二つをつなぎ、一つおきに取る。`odd` なら奇数番目。
    Unzip {
        /// 奇数番目を取るか。
        odd: bool,
    },
    /// 二つの同じ位置を組にして並べる。`odd` なら奇数番目。
    Transpose {
        /// 奇数番目を取るか。
        odd: bool,
    },
}
