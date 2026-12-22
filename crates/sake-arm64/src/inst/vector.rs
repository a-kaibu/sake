//! SIMD の整数・並べ替え・読み書きの命令の型。
//!
//! 一つの要素だけの形 (S・D など) と、並んだ要素の形 (4S など) は、要素の数 ([`Shape`]) だけが違う同じ命令として表す。

use super::{AddSub, Address};
use crate::fp::Precision;
use crate::state::{Gpr, Size, Span, Vreg};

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
    #[flux_rs::spec(fn(Precision) -> Self)]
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
    #[flux_rs::spec(fn(Self) -> Self)]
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
    /// 和の半分 (`round` なら 1 を足してから)。
    HalvingAdd {
        /// 丸めるか。
        round: bool,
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
        round: bool,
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
        round: bool,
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
    /// 元の値に、符号の扱いが逆の値を足して飽和する (SUQADD・USQADD)。`signed` は元の値と結果が符号つきか。
    AddMixed {
        /// 元の値と結果が符号つきか。
        signed: bool,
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
        signed: bool,
        /// 丸めるか。
        round: bool,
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
    pub from_signed: bool,
    /// 結果の範囲が符号つきか。
    pub to_signed: bool,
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
        signed: bool,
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
        signed: bool,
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
        signed: bool,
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
        signed: bool,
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
        signed: bool,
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
        round: bool,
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
        round: bool,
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
        signed: bool,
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
        signed: bool,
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
        signed: bool,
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

/// 要素を動かす命令と、即値の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrange {
    /// `within` ビットの塊ごとに、要素の並びを逆にする (REV16・REV32・REV64)。
    Reverse {
        /// 塊の幅。
        within: Lane,
        /// 結果の形。
        shape: Shape,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Vreg,
    },
    /// 要素の並べ替え。
    Permute {
        /// 並べ方。
        op: Permute,
        /// 結果の形。
        shape: Shape,
        /// 書き込み先。
        rd: Vreg,
        /// 一つ目。
        rn: Vreg,
        /// 二つ目。
        rm: Vreg,
    },
    /// 二つをつないだバイトの並びから取り出す (EXT)。
    Extract {
        /// 始めのバイトの番号。
        from: u32,
        /// 結果の形 (要素はバイト)。
        shape: Shape,
        /// 書き込み先。
        rd: Vreg,
        /// 下。
        rn: Vreg,
        /// 上。
        rm: Vreg,
    },
    /// 表を引く (TBL・TBX)。
    Table {
        /// 表のレジスタの数 (1 から 4)。
        registers: u32,
        /// 表の外の番号で、元の値を残すか (でなければ 0)。
        keep: bool,
        /// 結果の形 (要素はバイト)。
        shape: Shape,
        /// 書き込み先。
        rd: Vreg,
        /// 表の最初のレジスタ。
        rn: Vreg,
        /// 番号。
        rm: Vreg,
    },
    /// 一つの要素を全ての位置に写す (DUP。一つだけの形は MOV)。
    Duplicate {
        /// 結果の形。
        shape: Shape,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Vreg,
        /// 元の要素の番号。
        index: u32,
    },
    /// 汎用レジスタを全ての位置に写す (DUP。一つだけの形は FMOV)。
    FromGpr {
        /// 結果の形。
        shape: Shape,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Gpr,
    },
    /// 汎用レジスタを一つの要素に書き、他の要素は残す (INS)。
    InsertGpr {
        /// 要素の幅。
        lane: Lane,
        /// 書く要素の番号。
        index: u32,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Gpr,
    },
    /// 一つの要素を一つの要素に書き、他の要素は残す (INS)。
    InsertLane {
        /// 要素の幅。
        lane: Lane,
        /// 書く要素の番号。
        index: u32,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Vreg,
        /// 元の要素の番号。
        from: u32,
    },
    /// 一つの要素を汎用レジスタに書く (UMOV・SMOV・FMOV)。
    ToGpr {
        /// 符号で広げる幅。無ければ 0 で広げる。
        sign: Option<Size>,
        /// 要素の幅。
        lane: Lane,
        /// 元の要素の番号。
        index: u32,
        /// 書き込み先。
        rd: Gpr,
        /// 元。
        rn: Vreg,
    },
    /// 即値を書く (MOVI・MVNI・FMOV)。
    Immediate {
        /// レジスタ全体の値。
        value: u128,
        /// 書き込み先。
        rd: Vreg,
    },
    /// 即値とのビットごとの演算 (ORR・BIC)。
    LogicImmediate {
        /// 1 のビットを落とすか (でなければ立てる)。
        clear: bool,
        /// レジスタ全体の値。
        value: u128,
        /// 結果の形。
        shape: Shape,
        /// 書き込み先で、元の値。
        rd: Vreg,
    },
}

/// 構造体の読み書きの、レジスタとメモリの対応。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// レジスタの全ての要素。`members` 個のレジスタの同じ位置の要素がメモリで隣り合い、それを `groups` 回繰り返す。
    Whole {
        /// 一つのレジスタの形。
        shape: Shape,
        /// 繰り返しの数。
        groups: u32,
        /// 隣り合うレジスタの数。
        members: u32,
    },
    /// `members` 個のレジスタの、`index` 番目の要素だけ。
    One {
        /// 要素の幅。
        lane: Lane,
        /// 要素の番号。
        index: u32,
        /// レジスタの数。
        members: u32,
    },
    /// 一つの要素を、レジスタの全ての要素へ写す (読むだけ)。
    Replicate {
        /// 一つのレジスタの形。
        shape: Shape,
        /// レジスタの数。
        members: u32,
    },
}

impl Layout {
    /// 触れるバイト数。
    ///
    /// # 契約
    /// - 後: 触れる要素の数と幅の積 (64 以下) @test(sake-arm64::arm64 oracle::every_recorded_case_matches_the_model_of_arm)
    ///
    /// 篩型で絞らない: 数の範囲は解読が決める
    #[flux_rs::spec(fn(Self) -> u32)]
    #[must_use]
    pub const fn bytes(self) -> u32 {
        let (lane, elements) = match self {
            Layout::Whole { shape, groups, members } => (shape.lane, shape.count.wrapping_mul(groups).wrapping_mul(members)),
            Layout::One { lane, members, .. } => (lane, members),
            Layout::Replicate { shape, members } => (shape.lane, members),
        };
        lane.bits().wrapping_shr(3).wrapping_mul(elements)
    }
}

/// SIMD のレジスタとメモリの間の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VectorMemory {
    /// 読む。上の余りは 0 になる。
    Load {
        /// 大きさ。
        size: Span,
        /// 書き込み先。
        rt: Vreg,
        /// 番地。
        at: Address,
    },
    /// 書く。
    Store {
        /// 大きさ。
        size: Span,
        /// 値。
        rt: Vreg,
        /// 番地。
        at: Address,
    },
    /// 続く二つを読む。
    LoadPair {
        /// 一つの大きさ。
        size: Span,
        /// 番地の小さい側の書き込み先。
        rt: Vreg,
        /// 番地の大きい側の書き込み先。
        rt2: Vreg,
        /// 番地。
        at: Address,
    },
    /// 続く二つを書く。
    StorePair {
        /// 一つの大きさ。
        size: Span,
        /// 番地の小さい側の値。
        rt: Vreg,
        /// 番地の大きい側の値。
        rt2: Vreg,
        /// 番地。
        at: Address,
    },
    /// 構造体を読む (LD1 から LD4、LD1R から LD4R)。
    LoadStructure {
        /// 対応。
        layout: Layout,
        /// 最初の書き込み先。
        rt: Vreg,
        /// 番地。
        at: Address,
    },
    /// 構造体を書く (ST1 から ST4)。
    StoreStructure {
        /// 対応。
        layout: Layout,
        /// 最初の値。
        rt: Vreg,
        /// 番地。
        at: Address,
    },
}
