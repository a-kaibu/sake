//! SSE の作用の部品: スカラーの浮動小数点の作用、広いアクセスの大きさと書く値、演算の種類。

use sake_cpu::ieee::Size;

use sake_cpu::RegBits;
use sake_cpu::inst::sse::{Binary, Convert, Int, Lane, Mix, Predicate, Shift};

use super::Value;

/// SSE のスカラーの浮動小数点の作用。
///
/// どれも、MXCSR が既定 (全ての例外を隠し、最も近い値へ丸め、FTZ・DAZ
/// なし) で精度の例外のフラグ (PE) が立っているときだけ、例外のフラグを変えずに済む値 (NaN・無限大・非正規化数の
/// 入力も結果も無く、0 で割らず、下に溢れない) を自ら計算する。他は命令の前の状態で参照実行器へ抜け
/// (`sake_cpu::exec` が MXCSR どおりに計算する)、XMM も MXCSR も変えない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Float {
    /// ADDSS・SUBSS・MULSS・DIVSS・SQRTSS と SD の形: XMM `dst` の最下位の欄を `dst op src` (SQRT は
    /// `sqrt(src)`) にする。`src` は下位と上位の 32 ビット (単精度は下位だけを使う)。
    Scalar {
        /// 演算。
        op: Arith,
        /// 単精度か倍精度か。
        size: Size,
        /// 書く XMM の番号 (一つ目のオペランド)。
        dst: RegBits,
        /// 二つ目のオペランドの下位 32 ビット。
        low: Value,
        /// 二つ目のオペランドの上位 32 ビット (単精度では使わない)。
        high: Value,
    },
    /// ADDPS・SUBPD・MULPS・DIVPD・SQRTPS・MINPS・MAXPD などのパックの形: XMM `dst` の全ての欄を、欄ごとに
    /// `dst op src` (SQRT は `sqrt(src)`) にする。`src` は二つ目のオペランドの 32 ビットの欄 (下位から四つ。倍精度は
    /// 二つずつで一つの値)。例外のフラグを変えうる欄が一つでもあれば、命令の前の状態で参照実行器へ抜ける。
    Packed {
        /// 演算。
        op: Arith,
        /// 単精度 (欄が四つ) か倍精度 (欄が二つ) か。
        size: Size,
        /// 書く XMM の番号 (一つ目のオペランド)。
        dst: RegBits,
        /// 二つ目のオペランドの 32 ビットの欄 (下位から)。
        src: [Value; 4],
    },
    /// CVTSI2SS・CVTSI2SD: XMM `dst` の最下位の欄を、符号つきの 32 ビットの整数 `value` を変換した値にする。
    FromInt {
        /// 単精度か倍精度か。
        size: Size,
        /// 書く XMM の番号。
        dst: RegBits,
        /// 変換する整数。
        value: Value,
    },
    /// CVTDQ2PD: XMM `dst` の二つの倍精度の欄を、符号つきの 32 ビットの整数 `values` (下位から) を変換した値にする。
    /// 32 ビットの整数は倍精度で常に正確なので、MXCSR に依らず例外のフラグも変えない。
    FromInts {
        /// 書く XMM の番号。
        dst: RegBits,
        /// 変換する整数 (下位の欄から)。
        values: [Value; 2],
    },
    /// CVTSS2SI・CVTSD2SI (`truncate` なら CVTT の形): 浮動小数点の値を符号つきの 32 ビットの整数にした値を作る
    /// (結果は作用の値)。
    ToInt {
        /// 単精度か倍精度か。
        size: Size,
        /// 0 への切り捨てか (でなければ MXCSR の丸め)。
        truncate: bool,
        /// 変換する値の下位 32 ビット。
        low: Value,
        /// 変換する値の上位 32 ビット (単精度では使わない)。
        high: Value,
    },
    /// CVTPS2PI・CVTTPS2PI (`truncate`) の一方の欄: 二つの単精度の値 `values` (下位から) をまとめて符号つきの 32 ビットの
    /// 整数にし (例外のフラグは両方の分を一度に立てる。#XM で止まるときも x87 は MMX の状態に移る)、`upper` の方を作る (結果は作用の値)。命令はこの作用を欄ごとに
    /// 一つずつ、二つ持つ。
    ToIntPair {
        /// 0 への切り捨てか (でなければ MXCSR の丸め)。
        truncate: bool,
        /// 変換する二つの値 (下位の欄から)。
        values: [Value; 2],
        /// 上位の欄の結果を作るか。
        upper: bool,
    },
    /// COMISS・COMISD・UCOMISS・UCOMISD: XMM `a` の最下位の欄を二つ目のオペランドと比べ、命令の後の EFLAGS の STATUS の
    /// ビット (順序が無ければ ZF・PF・CF、小さければ CF、等しければ ZF) を作る (結果は作用の値)。
    CompareFlags {
        /// 単精度か倍精度か。
        size: Size,
        /// 静かな NaN でも無効な演算か (COMIS)。
        signaling: bool,
        /// 一つ目のオペランドの XMM の番号。
        a: RegBits,
        /// 二つ目のオペランドの下位 32 ビット。
        low: Value,
        /// 二つ目のオペランドの上位 32 ビット (単精度では使わない)。
        high: Value,
    },
    /// CVTSS2SD・CVTSD2SS: XMM `dst` の最下位の欄を、大きさ `from` の値をもう一方の大きさに丸めた値にする (上の欄はそのまま)。
    Resize {
        /// 読む値の大きさ。
        from: Size,
        /// 書く XMM の番号。
        dst: RegBits,
        /// 読む値の下位 32 ビット。
        low: Value,
        /// 読む値の上位 32 ビット (単精度では使わない)。
        high: Value,
    },
    /// 128 ビットの演算 (欄ごとの整数の演算、並べ替え・詰め込み、欄の並びの変換): XMM `dst` を `dst` と `src` の演算の結果に
    /// する (変換は `dst` を読まない)。整数の演算は MXCSR を読まず、必ず成功する。
    Vector {
        /// 演算。
        op: Vector,
        /// 書く XMM の番号 (一つ目のオペランド)。
        dst: RegBits,
        /// 二つ目のオペランドの 32 ビットの欄 (下位から)。
        src: [Value; 4],
    },
    /// PSLL・PSRL・PSRA (量は即値か、XMM・メモリの下位 64 ビット): XMM `dst` の幅 `lane` の欄ごとに、64 ビットの量だけずらす (論理
    /// なら欄の幅以上で 0、算術なら符号で埋める)。整数の演算なので MXCSR を読まず、必ず成功する。
    Shift {
        /// 向きと種類。
        op: Shift,
        /// 欄の幅。
        lane: Lane,
        /// 書く XMM の番号。
        dst: RegBits,
        /// ずらす量の下位と上位の 32 ビット。
        count: [Value; 2],
    },
}

impl Float {
    /// 値 (`Node::Load(作用の番号)`) を返す作用か (XMM へは書かない)。でなければ XMM へ書き、値は返さない。
    ///
    /// # 契約
    /// - 後: 整数への変換と COMIS・UCOMIS なら真 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub(crate) const fn yields(self) -> bool {
        match self {
            Float::ToInt { .. } | Float::ToIntPair { .. } | Float::CompareFlags { .. } => true,
            Float::Scalar { .. } | Float::Packed { .. } | Float::FromInt { .. } | Float::FromInts { .. } | Float::Resize { .. } | Float::Vector { .. } | Float::Shift { .. } => false,
        }
    }

    /// 番号で指す XMM (書く XMM。COMIS・UCOMIS は読む一つ目)。
    ///
    /// # 契約
    /// - 拒む: XMM を番号で指さない整数への変換なら `None`
    /// - 後: 書く XMM か、COMIS・UCOMIS の一つ目の XMM @test(smt_finds_a_wrong_transformation)
    #[must_use]
    pub(crate) const fn register(self) -> Option<RegBits> {
        match self {
            Float::ToInt { .. } | Float::ToIntPair { .. } => None,
            Float::CompareFlags { a: reg, .. } | Float::Scalar { dst: reg, .. } | Float::Packed { dst: reg, .. } | Float::FromInt { dst: reg, .. } | Float::FromInts { dst: reg, .. } | Float::Resize { dst: reg, .. } | Float::Vector { dst: reg, .. } | Float::Shift { dst: reg, .. } => Some(reg),
        }
    }
}

/// 広い読み書き (SSE の 64・128 ビットと x87 の 64・80 ビットのメモリのオペランド) の大きさ。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span {
    /// 8 バイト (32 ビットの欄が二つ)。
    Eight,
    /// 10 バイト (32 ビットの欄が三つ。最後の欄は下位 16 ビットだけが読んだ値で、上位はどの値でもありうる)。
    Ten,
    /// 16 バイト (32 ビットの欄が四つ)。
    Sixteen,
}

impl Span {
    /// バイト数。
    ///
    /// # 契約
    /// - 後: Eight は 8、Ten は 10、Sixteen は 16 @test(sse_blocks_match_the_reference) @flux
    #[must_use]
    #[flux_rs::spec(fn(Span[@s]) -> u32[if s == Span::Eight { 8 } else if s == Span::Ten { 10 } else { 16 }])]
    pub const fn bytes(self) -> u32 {
        match self {
            Span::Eight => 8,
            Span::Ten => 10,
            Span::Sixteen => 16,
        }
    }

    /// 32 ビットの欄の数。
    ///
    /// # 契約
    /// - 後: Eight は 2、Ten は 3、Sixteen は 4 @test(sse_blocks_match_the_reference) @flux
    #[must_use]
    #[flux_rs::spec(fn(Span[@s]) -> u8[if s == Span::Eight { 2 } else if s == Span::Ten { 3 } else { 4 }])]
    pub const fn lanes(self) -> u8 {
        match self {
            Span::Eight => 2,
            Span::Ten => 3,
            Span::Sixteen => 4,
        }
    }
}

/// 広い書き込みの値 (32 ビットの欄、下位の欄から)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chunk {
    /// 8 バイト。
    Eight([Value; 2]),
    /// 16 バイト。
    Sixteen([Value; 4]),
}

impl Chunk {
    /// 欄の値 (下位の欄から)。
    ///
    /// # 契約
    /// - 後: 欄の値の並び (Eight は二つ、Sixteen は四つ) @test(sse_blocks_match_the_reference)
    ///
    /// 篩型で絞らない: 並びの長さは種類 (Eight・Sixteen) が決める。長さと種類の対応は構造体の篩型が要り、絞るものがない
    #[must_use]
    pub const fn lanes(&self) -> &[Value] {
        match self {
            Chunk::Eight(lanes) => lanes,
            Chunk::Sixteen(lanes) => lanes,
        }
    }

    /// 大きさ。
    ///
    /// # 契約
    /// - 後: Eight は Span::Eight、Sixteen は Span::Sixteen @test(sse_blocks_match_the_reference)
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Chunk::Eight(_) => Span::Eight,
            Chunk::Sixteen(_) => Span::Sixteen,
        }
    }

    /// 欄の値を `map` で置き換えた値 (大きさは同じ)。
    ///
    /// # 契約
    /// - 後: 同じ大きさで、欄ごとに `map` を通した値 @test(simplify_and_dedupe_are_equivalent_on_sse_blocks)
    #[must_use]
    pub fn map(self, map: impl FnMut(Value) -> Value) -> Chunk {
        match self {
            Chunk::Eight(lanes) => Chunk::Eight(lanes.map(map)),
            Chunk::Sixteen(lanes) => Chunk::Sixteen(lanes.map(map)),
        }
    }
}

/// 持ち上げる浮動小数点の演算 (スカラーとパック)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arith {
    /// ADDSS・ADDSD。
    Add,
    /// SUBSS・SUBSD。
    Sub,
    /// MULSS・MULSD。
    Mul,
    /// DIVSS・DIVSD。
    Div,
    /// SQRTSS・SQRTSD。
    Sqrt,
    /// MINSS・MINSD: `dst < src` なら `dst`、でなければ `src` (NaN と、0 どうしは `src`)。
    Min,
    /// MAXSS・MAXSD: `dst > src` なら `dst`、でなければ `src` (NaN と、0 どうしは `src`)。
    Max,
    /// CMPSS・CMPSD・CMPPS・CMPPD: 述語が成り立つ欄を全て 1、成り立たない欄を全て 0。
    Compare(Predicate),
}

impl Arith {
    /// sake-cpu の同じ演算 (参照実行器と SSA の実行が共に `Sse::scalar` で計算する)。
    ///
    /// # 契約
    /// - 後: 同じ名前の sake_cpu::inst::sse::Float の演算 @test(sse_blocks_match_the_reference)
    #[must_use]
    pub const fn op(self) -> sake_cpu::inst::sse::Float {
        use sake_cpu::inst::sse::Float as Op;
        match self {
            Arith::Add => Op::Add,
            Arith::Sub => Op::Sub,
            Arith::Mul => Op::Mul,
            Arith::Div => Op::Div,
            Arith::Sqrt => Op::Sqrt,
            Arith::Min => Op::Min,
            Arith::Max => Op::Max,
            Arith::Compare(predicate) => Op::Compare(predicate),
        }
    }
}

/// 128 ビットのレジスタを二つ読んで一つ目へ書く演算 ([`Binary`] のうち、欄の値だけで決まる整数の演算と、欄の並びの変換)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vector {
    /// 欄ごとの整数の演算。
    Int(Int, Lane),
    /// 欄を並べ替える・混ぜる・詰める演算。
    Mix(Mix),
    /// 欄の並びの変換 (一つ目のオペランドは読まない)。
    Convert(Convert),
}

impl Vector {
    /// 計算する演算 (参照実行器と同じ [`sake_cpu::sse::Mxcsr::binary`] が計算する)。
    ///
    /// # 契約
    /// - 後: 同じ演算の [`Binary`] @test(sse_blocks_match_the_reference)
    #[must_use]
    pub(crate) const fn binary(self) -> Binary {
        match self {
            Vector::Int(op, lane) => Binary::Int(op, lane),
            Vector::Mix(op) => Binary::Mix(op),
            Vector::Convert(kind) => Binary::Convert(kind),
        }
    }
}
