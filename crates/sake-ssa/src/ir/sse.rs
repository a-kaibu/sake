//! SSE の作用の部品: スカラーの浮動小数点の作用、広いアクセスの大きさと書く値、演算の種類。

use sake_cpu::ieee::Size;

use sake_cpu::RegBits;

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
    #[flux_rs::spec(fn(&Chunk) -> &[Value])]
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
    pub fn map(self, map: impl Fn(Value) -> Value) -> Chunk {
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
        }
    }
}
