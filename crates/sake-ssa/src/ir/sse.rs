//! SSE の作用の部品: スカラーの浮動小数点の作用、広いアクセスの大きさと書く値、演算の種類。


use sake_cpu::inst::sse::{Binary, Convert, Int, Lane, Mix, Predicate};

use super::Value;

mod float;
pub use self::float::{Float};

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
