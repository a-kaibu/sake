//! ブロックが表す CPU の種類: 値の幅 ([`Word`]) と、入口の状態・命令の後の状態・作用・遅延したフラグの演算の型 ([`Isa`])。
//!
//! 値の番号の約束・簡約・重複した読み出しの削減・翻訳の検証の問いは、CPU の種類によらない ([`crate::ir::Block`] の引数
//! `M`)。CPU ごとに違うもの (作用の種類、XMM の数、フラグの作り方) は、その CPU の型が持つ。32 ビットの x86 は [`X86`]。

use alloc::string::String;
use core::array::IntoIter;
use core::fmt::{Debug, LowerHex};
use core::hash::Hash;
use core::iter::Flatten;
use core::ops::{BitAnd, BitOr, BitXor, Not};

use crate::ir::{EffectId, Kind, Lanes, Value};

mod x86;
pub use self::x86::X86;

/// ブロックの値の一語。32 ビットの CPU は `u32`、64 ビットの CPU は `u64`。
///
/// 簡約が何度も使う演算だけを持つ。他の演算 (上位の積・割り算・比較) は、どちらの幅も収まる 128 ビットの整数で
/// 一度だけ書く ([`crate::ir::Bin::apply`]・[`crate::ir::Wide::apply`])。
pub trait Word: Copy + Default + Eq + Ord + Hash + Debug + LowerHex + From<u32> + Into<u128> + BitAnd<Output = Self> + BitOr<Output = Self> + BitXor<Output = Self> + Not<Output = Self> {
    /// ビットの数 (32 か 64)。
    const BITS: u32;
    /// 全てのビットが 1 の値。
    const MAX: Self;

    /// 下位 32 ビット。
    ///
    /// # 契約
    /// - 後: 下位 32 ビット @test(word_operations_mean_what_their_wide_forms_compute)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self) -> u32)]
    fn low(self) -> u32;
    /// 0 で広げた 64 ビット。
    ///
    /// # 契約
    /// - 後: 上の桁を 0 にした 64 ビットの値 @test(word_operations_mean_what_their_wide_forms_compute)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self) -> u64)]
    fn long(self) -> u64;
    /// 128 ビットの整数の下位の一語。
    ///
    /// # 契約
    /// - 後: 128 ビットの整数の下位の一語 @test(word_operations_mean_what_their_wide_forms_compute)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(u128) -> Self)]
    fn truncate(wide: u128) -> Self;
    /// 符号つきの値。
    ///
    /// # 契約
    /// - 後: 符号つきの値 @test(word_operations_mean_what_their_wide_forms_compute)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self) -> i128)]
    fn signed(self) -> i128;
    /// 和 (2 の BITS 乗を法とする)。
    ///
    /// # 契約
    /// - 後: 和 (2 の BITS 乗を法とする) @test(word_operations_mean_what_their_wide_forms_compute)
    #[must_use]
    fn wrapping_add(self, other: Self) -> Self;
    /// 差 (2 の BITS 乗を法とする)。
    ///
    /// # 契約
    /// - 後: 差 (2 の BITS 乗を法とする) @test(word_operations_mean_what_their_wide_forms_compute)
    #[must_use]
    fn wrapping_sub(self, other: Self) -> Self;
    /// 積 (2 の BITS 乗を法とする)。
    ///
    /// # 契約
    /// - 後: 積 (2 の BITS 乗を法とする) @test(word_operations_mean_what_their_wide_forms_compute)
    #[must_use]
    fn wrapping_mul(self, other: Self) -> Self;
    /// 左シフト (量は BITS で割った余り)。
    ///
    /// # 契約
    /// - 後: 左シフト (量は BITS で割った余り) @test(word_operations_mean_what_their_wide_forms_compute)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self, u32) -> Self)]
    #[must_use]
    fn wrapping_shl(self, by: u32) -> Self;
    /// 論理右シフト (量は BITS で割った余り)。
    ///
    /// # 契約
    /// - 後: 論理右シフト (量は BITS で割った余り) @test(word_operations_mean_what_their_wide_forms_compute)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self, u32) -> Self)]
    #[must_use]
    fn wrapping_shr(self, by: u32) -> Self;
    /// 算術右シフト (量は BITS で割った余り)。
    ///
    /// # 契約
    /// - 後: 算術右シフト (量は BITS で割った余り) @test(word_operations_mean_what_their_wide_forms_compute)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self, u32) -> Self)]
    #[must_use]
    fn wrapping_sar(self, by: u32) -> Self;
    /// 上から続く 0 のビットの数 (0 なら BITS)。
    ///
    /// # 契約
    /// - 後: 上から続く 0 のビットの数 (0 なら BITS) @test(word_operations_mean_what_their_wide_forms_compute)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self) -> u32)]
    fn leading_zeros(self) -> u32;
    /// 下から続く 0 のビットの数 (0 なら BITS)。
    ///
    /// # 契約
    /// - 後: 下から続く 0 のビットの数 (0 なら BITS) @test(word_operations_mean_what_their_wide_forms_compute)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self) -> u32)]
    fn trailing_zeros(self) -> u32;
}

impl Word for u32 {
    const BITS: u32 = u32::BITS;
    const MAX: u32 = u32::MAX;

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self) -> u32)]
    fn low(self) -> u32 {
        self
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self) -> u64)]
    fn long(self) -> u64 {
        u64::from(self)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(u128) -> u32)]
    fn truncate(wide: u128) -> u32 {
        let [a, b, c, d, ..] = wide.to_le_bytes();
        u32::from_le_bytes([a, b, c, d])
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self) -> i128)]
    fn signed(self) -> i128 {
        i128::from(self.cast_signed())
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self, u32) -> u32)]
    fn wrapping_add(self, other: u32) -> u32 {
        u32::wrapping_add(self, other)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self, u32) -> u32)]
    fn wrapping_sub(self, other: u32) -> u32 {
        u32::wrapping_sub(self, other)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self, u32) -> u32)]
    fn wrapping_mul(self, other: u32) -> u32 {
        u32::wrapping_mul(self, other)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self, u32) -> u32)]
    fn wrapping_shl(self, by: u32) -> u32 {
        u32::wrapping_shl(self, by)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self, u32) -> u32)]
    fn wrapping_shr(self, by: u32) -> u32 {
        u32::wrapping_shr(self, by)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self, u32) -> u32)]
    fn wrapping_sar(self, by: u32) -> u32 {
        self.cast_signed().wrapping_shr(by).cast_unsigned()
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self) -> u32)]
    fn leading_zeros(self) -> u32 {
        u32::leading_zeros(self)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self) -> u32)]
    fn trailing_zeros(self) -> u32 {
        u32::trailing_zeros(self)
    }
}

impl Word for u64 {
    const BITS: u32 = u64::BITS;
    const MAX: u64 = u64::MAX;

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self) -> u32)]
    fn low(self) -> u32 {
        let [a, b, c, d, ..] = self.to_le_bytes();
        u32::from_le_bytes([a, b, c, d])
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self) -> u64)]
    fn long(self) -> u64 {
        self
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(u128) -> u64)]
    fn truncate(wide: u128) -> u64 {
        let [a, b, c, d, e, f, g, h, ..] = wide.to_le_bytes();
        u64::from_le_bytes([a, b, c, d, e, f, g, h])
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self) -> i128)]
    fn signed(self) -> i128 {
        i128::from(self.cast_signed())
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self, u64) -> u64)]
    fn wrapping_add(self, other: u64) -> u64 {
        u64::wrapping_add(self, other)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self, u64) -> u64)]
    fn wrapping_sub(self, other: u64) -> u64 {
        u64::wrapping_sub(self, other)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self, u64) -> u64)]
    fn wrapping_mul(self, other: u64) -> u64 {
        u64::wrapping_mul(self, other)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self, u32) -> u64)]
    fn wrapping_shl(self, by: u32) -> u64 {
        u64::wrapping_shl(self, by)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self, u32) -> u64)]
    fn wrapping_shr(self, by: u32) -> u64 {
        u64::wrapping_shr(self, by)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self, u32) -> u64)]
    fn wrapping_sar(self, by: u32) -> u64 {
        self.cast_signed().wrapping_shr(by).cast_unsigned()
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self) -> u32)]
    fn leading_zeros(self) -> u32 {
        u64::leading_zeros(self)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self) -> u32)]
    fn trailing_zeros(self) -> u32 {
        u64::trailing_zeros(self)
    }
}

/// 定数 `k` のずらす量 (一語のビットの数で割った余り)。
///
/// # 契約
/// - 後: `k` を一語のビットの数 (2 の冪) で割った余り
///
/// 篩型で絞らない: 上限は一語のビットの数で、型ごとの定数は篩型に書けない
#[flux_rs::spec(fn(W) -> u32)]
pub(crate) fn amount<W: Word>(k: W) -> u32 {
    k.low() & W::BITS.wrapping_sub(1)
}

/// 読み出しの作用: 重複した読み出しの削減が比べる番地と幅 (バイト数)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Read {
    /// 番地。
    pub addr: Value,
    /// バイト数。
    pub bytes: u32,
}

/// 検証の問いが比べる、作用が使う値のビット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    /// 下位の `bits` ビット (一語のビットの数を越えれば全て)。
    Low(u32),
    /// 0 か 0 でないかだけ。
    NonZero,
}

/// 作用が使う値の列 (多くて `N` 個)。
pub type Operands<const N: usize> = Flatten<IntoIter<Option<Value>, N>>;

/// ブロックの作用。
pub trait Action: Copy + Debug + Eq {
    /// 使う値の列。
    type Operands: Iterator<Item = Value>;
    /// 使う値 (番地と書く値など)。同じ種類の作用なら同じ数を同じ順に返す。
    ///
    /// # 契約
    /// - 後: 使う値 (番地と書く値など)。同じ種類の作用なら同じ数を同じ順に返す @test(simplify_is_equivalent_on_random_blocks)
    fn operands(self) -> Self::Operands;
    /// 使う値を `map` で置き換えた作用 (種類・幅・作用の番号は変えない)。
    ///
    /// # 契約
    /// - 後: 使う値を `map` で置き換えた作用 (種類・幅・作用の番号は変えない) @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    fn map(self, map: impl FnMut(Value) -> Value) -> Self;
    /// 参照する前の作用の番号を `map` で付け直した作用。付け直せなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 付け直せなければ `None`
    /// - 後: 参照する前の作用の番号を `map` で付け直した作用。付け直せなければ `None` @test(simplify_is_equivalent_on_random_blocks)
    fn renumber(self, map: impl FnOnce(EffectId) -> Option<EffectId>) -> Option<Self>;
    /// 値 (`Node::Load(作用の番号)`) を返すか。
    ///
    /// # 契約
    /// - 後: 値 (`Node::Load(作用の番号)`) を返すか @test(simplify_is_equivalent_on_random_blocks)
    fn yields(self) -> bool;
    /// 返す値の種類。実装が決めなければ一語。
    ///
    /// # 契約
    /// - 後: [`Action::yields`] の値が一語か 128 ビットか @test(blocks_that_confuse_words_and_vectors_are_refused)
    fn kind(self) -> Kind {
        Kind::Word
    }
    /// 使う値 ([`Action::operands`] の順) の `at` 番目の種類。実装が決めなければ一語。
    ///
    /// # 契約
    /// - 後: `at` 番目に使う値が一語か 128 ビットか @test(blocks_that_confuse_words_and_vectors_are_refused)
    ///
    /// 篩型で絞らない: 位置はどの値でも (外の位置の種類は誰も使わない)
    #[flux_rs::spec(fn(Self, usize) -> Kind)]
    fn operand(self, _at: usize) -> Kind {
        Kind::Word
    }
    /// メモリの内容を変えうるか。
    ///
    /// # 契約
    /// - 後: メモリの内容を変えうるか @test(simplify_is_equivalent_on_random_blocks)
    fn writes_memory(self) -> bool;
    /// 前の同じ読み出しの値で置き換えてよい読み出しなら、その番地と幅。
    ///
    /// # 契約
    /// - 拒む: 前の値で置き換えられない作用なら `None`
    /// - 後: 前の同じ読み出しの値で置き換えてよい読み出しなら、その番地と幅 @test(simplify_is_equivalent_on_random_blocks)
    fn read(self) -> Option<Read>;
    /// 命令 `effects` (作用の列) と、ブロックの全ての作用の並びの約束 (書く作用の後に置けるもの、欄の読み出しが指す
    /// 広い読み出し、混ぜられない作用) が成り立つか。実装が決めなければ、書く作用が命令の最後の一つだけという約束。
    ///
    /// # 契約
    /// - 後: 命令 `effects` (作用の列) と、ブロックの全ての作用の並びの約束 (書く作用の後に置けるもの、欄の読み出しが指す 広い読み出し、混ぜられない作用) が成り立つか @test(simplify_is_equivalent_on_random_blocks)
    ///
    /// 篩型で絞らない: 作用の並びの約束は列の全体の性質で、篩型に書けない
    #[flux_rs::spec(fn<I>(&[Self], I) -> bool)]
    fn ordered<'a, I: Iterator<Item = &'a [Self]>>(_all: &'a [Self], instructions: I) -> bool
    where
        Self: 'a,
    {
        stores_end_instructions(instructions)
    }
    /// 使う値を除いて `other` と同じ作用か (種類・幅・番号)。
    ///
    /// # 契約
    /// - 後: 使う値を除いて `other` と同じ作用か (種類・幅・番号) @test(simplify_is_equivalent_on_random_blocks)
    fn same_kind(&self, other: &Self) -> bool;
    /// 返す値のうち、読んだビットの数 (残りの上のビットは 0。一語のビットの数を越えない)。
    ///
    /// # 契約
    /// - 後: 返す値のうち、読んだビットの数 (残りの上のビットは 0。一語のビットの数を越えない) @test(simplify_is_equivalent_on_random_blocks)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self) -> u32)]
    fn loaded_bits(self) -> u32;
    /// 使う値 ([`Action::operands`] の順) のうち、`at` 番目の比べるビット。
    ///
    /// # 契約
    /// - 後: 使う値 ([`Action::operands`] の順) のうち、`at` 番目の比べるビット @test(simplify_is_equivalent_on_random_blocks)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self, usize) -> Seen)]
    fn seen(self, at: usize) -> Seen;
}

/// メモリへ書く作用が、どの命令でも最後の作用だけか (書いた後に命令が止まらない)。
///
/// # 契約
/// - 後: 全ての命令で、最後でない作用がメモリへ書かないか @test(x64_blocks_and_their_rewrites_match_the_reference) @test(arm64_blocks_and_their_rewrites_match_the_reference)
///
/// 篩型で絞らない: 作用の並びの約束は列の全体の性質で、篩型に書けない
#[flux_rs::spec(fn<A, I>(I) -> bool)]
pub(crate) fn stores_end_instructions<'a, A: Action + 'a, I: Iterator<Item = &'a [A]>>(mut instructions: I) -> bool {
    instructions.all(|effects| !effects.iter().rev().skip(1).any(|effect| effect.writes_memory()))
}

/// 命令の後の状態 (statepoint)。
pub trait Statepoint: Copy + Debug + Eq {
    /// 使う値の列。
    type Values: Iterator<Item = Value>;
    /// 使う値。どの状態も同じ数を同じ順に返す。
    ///
    /// # 契約
    /// - 後: 使う値。どの状態も同じ数を同じ順に返す @test(simplify_is_equivalent_on_random_blocks)
    fn values(self) -> Self::Values;
    /// フラグの値。
    ///
    /// # 契約
    /// - 後: 命令の後のフラグの値 @test(simplify_is_equivalent_on_random_blocks) @test(x64_blocks_and_their_rewrites_match_the_reference)
    fn flags(self) -> Value;
    /// 次の命令の番地の値。
    ///
    /// # 契約
    /// - 後: 次の命令の番地の値 @test(simplify_is_equivalent_on_random_blocks) @test(x64_blocks_and_their_rewrites_match_the_reference)
    fn next(self) -> Value;
    /// 値を `map` で ([`Statepoint::values`] と同じ順に) 置き換えた状態。
    ///
    /// # 契約
    /// - 後: 値を `map` で ([`Statepoint::values`] と同じ順に) 置き換えた状態 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    fn map(self, map: impl FnMut(Value) -> Value) -> Self;
    /// [`Statepoint::values`] の `at` 番目の種類。実装が決めなければ一語。
    ///
    /// # 契約
    /// - 後: `at` 番目の値が一語か 128 ビットか @test(blocks_that_confuse_words_and_vectors_are_refused)
    ///
    /// 篩型で絞らない: 位置はどの値でも (外の位置の種類は誰も使わない)
    #[flux_rs::spec(fn(usize) -> Kind)]
    #[must_use]
    fn operand(_at: usize) -> Kind {
        Kind::Word
    }
}

/// ブロックの入口の状態の名前。
pub trait Entry: Copy + Debug + Eq + Hash {
    /// 入口のフラグ (x86 の EFLAGS、Arm64 の NZCV)。
    const FLAGS: Self;
    /// 全ての入口の状態の列。
    type All: Iterator<Item = Self>;
    /// 全ての入口の状態 (一度ずつ)。
    ///
    /// # 契約
    /// - 後: 全ての入口の状態 (一度ずつ) @test(simplify_is_equivalent_on_random_blocks)
    fn all() -> Self::All;
    /// 検証の問いの中の変数の名前 (違う状態は違う名前)。
    ///
    /// # 契約
    /// - 後: 検証の問いの中の変数の名前 (違う状態は違う名前) @test(simplify_is_equivalent_on_random_blocks)
    fn name(self) -> String;
    /// 値の種類。実装が決めなければ一語。
    ///
    /// # 契約
    /// - 後: 入口の値が一語か 128 ビットか @test(blocks_that_confuse_words_and_vectors_are_refused)
    fn kind(self) -> Kind {
        Kind::Word
    }
}

/// 遅延したフラグの演算: 二つの引数と前のフラグから、フラグの値を作る。
pub trait LazyFlags: Copy + Debug + Eq {
    /// 状態の記憶に置く番号 (0 は「遅延していない」)。
    ///
    /// # 契約
    /// - 後: 演算ごとに違う、1 以上の番号 @test(lazy_codes_round_trip)
    #[flux_rs::spec(fn(Self) -> u32{v: v >= 1})]
    fn code(self) -> u32;
    /// 番号 `code` の演算。
    ///
    /// # 契約
    /// - 拒む: 演算の番号でなければ `None`
    /// - 後: [`LazyFlags::code`] の逆 @test(lazy_codes_round_trip)
    ///
    /// 篩型で絞らない: 番号はどの値でも (知らない番号は拒む)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    fn from_code(code: u32) -> Option<Self>;
    /// 演算が決めるフラグのビット。
    ///
    /// # 契約
    /// - 後: 演算が決めるフラグのビット @test(lazy_flags_match_the_reference_alu)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self) -> u32)]
    fn defines(self) -> u32;
    /// 引数 `a`・`b` と前のフラグ `prior` から作ったフラグ (決めないビットは前のまま)。
    ///
    /// # 契約
    /// - 後: 参照実行器の演算の後のフラグ @test(lazy_flags_match_the_reference_alu) @test(x64_blocks_and_their_rewrites_match_the_reference)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self, u64, u64, u32) -> u32)]
    fn flags(self, a: u64, b: u64, prior: u32) -> u32;
    /// 決めない状態フラグ (前の値のまま残すもの) があるか。
    ///
    /// # 契約
    /// - 後: 状態フラグのうち演算が決めないものがあれば真 @test(demanded_bits_cover_every_observed_bit)
    fn keeps_some(self) -> bool;
}

/// CPU の種類。
pub trait Isa: Copy + Debug + Eq {
    /// 値の一語。番地もこの幅。
    type Word: Word;
    /// 入口の状態。
    type Input: Entry;
    /// 命令の後の状態。
    type State: Statepoint;
    /// 作用。
    type Effect: Action;
    /// 遅延したフラグの演算。
    type LazyOp: LazyFlags;
    /// 128 ビットの値の演算。
    type Lanes: Lanes;
}
