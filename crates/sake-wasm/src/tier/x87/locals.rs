//! 最適化の段の x87 の局所変数の番号の並び。

/// x87 の局所変数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::tier) struct Locals {
    /// 周の入口の TOP (i32。周を繰り返しても変わらない)。
    pub(in crate::tier) top: u32,
    /// 状態語の持つビット (i32)。
    pub(in crate::tier) sw: u32,
    /// 制御語 (i32)。
    pub(in crate::tier) cw: u32,
    /// 周の入口の C1 の演算の番号 (i32、[`abi::X87_C1`])。
    pub(in crate::tier) kind: u32,
    /// 周の入口の FIP (i32)。
    pub(in crate::tier) ip: u32,
    /// 入口の形と値を確かめたか (i32)。
    pub(in crate::tier) ok: u32,
    /// 四則と平方根を速い経路で計算できるか (i32: PE が立ち、制御語の精度がブロックの形の精度・最も近い値への丸め)。
    pub(in crate::tier) arith_ok: u32,
    /// FST m32 を速い経路で行えるか (i32: PE が立ち、最も近い値への丸め)。
    pub(in crate::tier) single_ok: u32,
    /// PE が立っているか (i32: FIST・FRNDINT)。
    pub(in crate::tier) pe: u32,
    /// 作業用の i32。
    pub(in crate::tier) tmp: [u32; 2],
    /// Wasm の中の四則で切り上げるか (i32)。
    pub(in crate::tier) round_up: u32,
    /// Wasm の中の四則の結果の符号 (i32、ビット 15)。
    pub(in crate::tier) sign: u32,
    /// 足し算で小さい方を寄せる桁の数 (i32)。
    pub(in crate::tier) distance: u32,
    /// RC を置く i32 の最初。
    pub(in crate::tier) rc_first: u32,
    /// 周の入口の C1 の一つ目・二つ目の値 (i64 のビット)。
    pub(in crate::tier) c1_a: u32,
    /// 周の入口の C1 の二つ目の値。
    pub(in crate::tier) c1_b: u32,
    /// 作業用の i64。
    pub(in crate::tier) wide: [u32; 1],
    /// Wasm の中の四則の途中の値を置く i64 (初めの二つは正規化した仮数の上位と下位)。
    pub(in crate::tier) product: [u32; 5],
    /// メモリへ書いた 8 バイトの値 (転送に使う。書いたときのメモリの内容そのもの)。
    pub(in crate::tier) fwd: u32,
    /// 相対の欄ごとの周の入口の値 (f64)。入口で読む欄と、周を繰り返すなら周の中で書く欄だけが局所変数を持つ。ほかの欄は
    /// `u32::MAX` (読まない。読めば module の検証で落ちる)。
    pub(in crate::tier) home: [u32; 8],
    /// 新しい値の f64 (80 ビットの形なら仮数の i64) の最初。
    pub(in crate::tier) value_first: u32,
    /// 80 ビットの形の値の、符号と指数の i32 の番号から仮数の i64 の番号を引いた数 (32 ビットで回る)。
    pub(in crate::tier) companion: u32,
}

/// i32 の局所変数の数 (RC を除く)。
pub(in crate::tier) const I32_LOCALS: u32 = 14;
/// i64 の局所変数の数 (メモリへ書いた値の転送に使う fwd は、置くブロックではこの一つ後ろ)。
pub(in crate::tier) const I64_LOCALS: u32 = 8;

impl Locals {
    /// i32 を `int` から、i64 を `wide` から、f64 を `real` から並べる (home を持つのは `homes` のビットの欄だけ)。
    pub(in crate::tier) fn new(int: u32, wide: u32, real: u32, homes: u8) -> Locals {
        let i = |n: u32| int.saturating_add(n);
        let w = |n: u32| wide.saturating_add(n);
        let r = |n: u32| real.saturating_add(n);
        let mut home = [u32::MAX; 8];
        let mut next = real;
        for (slot, at) in (0u32..).zip(&mut home) {
            if homes & (1u8 << slot) != 0 {
                *at = next;
                next = next.saturating_add(1);
            }
        }
        Locals {
            top: i(0),
            sw: i(1),
            cw: i(2),
            kind: i(3),
            ip: i(4),
            ok: i(5),
            arith_ok: i(6),
            single_ok: i(7),
            pe: i(8),
            tmp: [i(9), i(10)],
            round_up: i(11),
            sign: i(12),
            distance: i(13),
            rc_first: i(I32_LOCALS),
            c1_a: w(0),
            c1_b: w(1),
            wide: [w(2)],
            product: [w(3), w(4), w(5), w(6), w(7)],
            fwd: w(8),
            home,
            value_first: r(homes.count_ones()),
            companion: i(I32_LOCALS).wrapping_sub(real),
        }
    }

    /// 80 ビットの形の値 `value` (仮数の i64 の局所変数) の、符号と指数の i32 の局所変数。
    pub(in crate::tier) const fn exponent(&self, value: u32) -> u32 {
        value.wrapping_add(self.companion)
    }

    /// 値の局所変数 (f64。80 ビットの形なら i64 と i32 の組) の数。
    pub(in crate::tier) const fn reals(values: u32, homes: u8) -> u32 {
        values.saturating_add(homes.count_ones())
    }
}
