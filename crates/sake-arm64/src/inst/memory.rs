//! 汎用レジスタとメモリの間の命令。

use super::{Extend, MemSize};
use crate::state::{Gpr, Size};

/// 読んだ値をレジスタの幅へ広げる仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widen {
    /// 0 で 64 ビットへ広げる。
    Zero,
    /// 符号で広げ、レジスタの幅へ切り詰める (W なら上の 32 ビットは 0)。
    Sign(Size),
}

/// 基底のレジスタへの書き戻し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Writeback {
    /// 書き戻さない。ずらした番地に触れる。
    None,
    /// ずらした番地に触れ、それを書き戻す。
    Before,
    /// 基底の番地に触れ、ずらした番地を書き戻す。
    After,
}

/// 番地の作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Address {
    /// 基底と即値。
    Offset {
        /// 基底 (X か SP)。
        rn: Gpr,
        /// 足す量 (2 の補数)。
        offset: u64,
        /// 書き戻し。
        writeback: Writeback,
    },
    /// 基底と、広げてずらしたレジスタ。
    Index {
        /// 基底 (X か SP)。
        rn: Gpr,
        /// 足すレジスタ。
        rm: Gpr,
        /// 広げ方。
        extend: Extend,
        /// 左へずらす量 (0 か、要素の大きさの対数)。
        amount: u32,
    },
    /// 基底の番地に触れ、その後に基底へレジスタを足す (SIMD の構造体の読み書き)。
    AfterIndex {
        /// 基底 (X か SP)。
        rn: Gpr,
        /// 足すレジスタ。
        rm: Gpr,
    },
    /// PC からの距離 (2 の補数、4 の倍数)。
    Literal(u64),
}

/// 他のスレッドから見える順序の約束。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    /// 後の読み書きは、この読み出しより前に見えない。
    pub acquire: bool,
    /// 前の読み書きは、この書き込みより後に見えない。
    pub release: bool,
}

impl Order {
    /// 約束なし。
    pub const RELAXED: Order = Order { acquire: false, release: false };
}

/// メモリの値とレジスタから新しい値を作る演算 (LSE の LD<演算>)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtomicOp {
    /// 足す。
    Add,
    /// レジスタで 1 のビットを落とす。
    Clear,
    /// 排他的和。
    Xor,
    /// 和。
    Set,
    /// 符号つきの大きい方。
    SignedMax,
    /// 符号つきの小さい方。
    SignedMin,
    /// 符号なしの大きい方。
    UnsignedMax,
    /// 符号なしの小さい方。
    UnsignedMin,
    /// レジスタの値に置き換える (SWP)。
    Swap,
}

/// 二つ続きのレジスタ (CASP)。番号の小さい方は偶数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    /// 番地の小さい側。
    pub low: Gpr,
    /// 番地の大きい側。
    pub high: Gpr,
}

/// メモリに触れる命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Memory {
    /// 読む。
    Load {
        /// 読む大きさ。
        size: MemSize,
        /// 広げ方。
        widen: Widen,
        /// 書き込み先。
        rt: Gpr,
        /// 番地。
        at: Address,
    },
    /// 書く。
    Store {
        /// 書く大きさ。
        size: MemSize,
        /// 値。
        rt: Gpr,
        /// 番地。
        at: Address,
    },
    /// 続く二つを読む (LDP・LDNP・LDPSW)。
    LoadPair {
        /// 一つの大きさ。
        size: Size,
        /// 広げ方。
        widen: Widen,
        /// 番地の小さい側の書き込み先。
        rt: Gpr,
        /// 番地の大きい側の書き込み先。
        rt2: Gpr,
        /// 番地。
        at: Address,
    },
    /// 続く二つを書く (STP・STNP)。
    StorePair {
        /// 一つの大きさ。
        size: Size,
        /// 番地の小さい側の値。
        rt: Gpr,
        /// 番地の大きい側の値。
        rt2: Gpr,
        /// 番地。
        at: Address,
    },
    /// 順序つきで読む (LDAR)。
    LoadAcquire {
        /// 読む大きさ。
        size: MemSize,
        /// 書き込み先。
        rt: Gpr,
        /// 番地のレジスタ。
        rn: Gpr,
    },
    /// 順序つきで書く (STLR)。
    StoreRelease {
        /// 書く大きさ。
        size: MemSize,
        /// 値。
        rt: Gpr,
        /// 番地のレジスタ。
        rn: Gpr,
    },
    /// 読んで、排他の印をつける (LDXR・LDAXR)。
    LoadExclusive {
        /// 読む大きさ。
        size: MemSize,
        /// 順序の約束。
        order: Order,
        /// 書き込み先。
        rt: Gpr,
        /// 番地のレジスタ。
        rn: Gpr,
    },
    /// 続く二つを読んで、排他の印をつける (LDXP・LDAXP)。
    LoadExclusivePair {
        /// 一つの大きさ。
        size: Size,
        /// 順序の約束。
        order: Order,
        /// 番地の小さい側の書き込み先。
        rt: Gpr,
        /// 番地の大きい側の書き込み先。
        rt2: Gpr,
        /// 番地のレジスタ。
        rn: Gpr,
    },
    /// 排他の印が残っていれば書いて `rs` を 0、でなければ `rs` を 1 にする (STXR・STLXR)。
    StoreExclusive {
        /// 書く大きさ。
        size: MemSize,
        /// 順序の約束。
        order: Order,
        /// 成否の書き込み先 (W)。
        rs: Gpr,
        /// 値。
        rt: Gpr,
        /// 番地のレジスタ。
        rn: Gpr,
    },
    /// 排他の印が残っていれば続く二つを書く (STXP・STLXP)。
    StoreExclusivePair {
        /// 一つの大きさ。
        size: Size,
        /// 順序の約束。
        order: Order,
        /// 成否の書き込み先 (W)。
        rs: Gpr,
        /// 番地の小さい側の値。
        rt: Gpr,
        /// 番地の大きい側の値。
        rt2: Gpr,
        /// 番地のレジスタ。
        rn: Gpr,
    },
    /// 一つの単位として読み、演算の結果を書き、元の値を `rt` に置く (LDADD・SWP など)。
    Atomic {
        /// 演算。
        op: AtomicOp,
        /// 大きさ。
        size: MemSize,
        /// 順序の約束。
        order: Order,
        /// 演算の相手。
        rs: Gpr,
        /// 元の値の書き込み先。
        rt: Gpr,
        /// 番地のレジスタ。
        rn: Gpr,
    },
    /// メモリが `rs` と等しければ `rt` を書き、元の値を `rs` に置く (CAS)。
    CompareSwap {
        /// 大きさ。
        size: MemSize,
        /// 順序の約束。
        order: Order,
        /// 比べる値で、元の値の書き込み先。
        rs: Gpr,
        /// 書く値。
        rt: Gpr,
        /// 番地のレジスタ。
        rn: Gpr,
    },
    /// 続く二つについての比べて交換 (CASP)。
    CompareSwapPair {
        /// 一つの大きさ。
        size: Size,
        /// 順序の約束。
        order: Order,
        /// 比べる値で、元の値の書き込み先。
        rs: Pair,
        /// 書く値。
        rt: Pair,
        /// 番地のレジスタ。
        rn: Gpr,
    },
}
