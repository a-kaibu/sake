//! ブロックが表す CPU の種類: 値の幅 ([`Word`]) と、入口の状態・命令の後の状態・作用・遅延したフラグの演算の型 ([`Isa`])。
//!
//! 値の番号の約束・簡約・重複した読み出しの削減・翻訳の検証の問いは、CPU の種類によらない ([`crate::ir::Block`] の引数
//! `M`)。CPU ごとに違うもの (作用の種類、XMM の数、フラグの作り方) は、その CPU の型が持つ。32 ビットの x86 は [`X86`]。

use alloc::string::String;
use core::array::IntoIter;
use core::fmt::Debug;
use core::hash::Hash;
use core::iter::Flatten;

use crate::ir::{EffectId, Kind, Lanes, LazyKind, Value};

mod x86;
pub use self::x86::X86;

mod word;
pub use self::word::{Word};
pub(crate) use self::word::{amount};

/// 読み出しの作用: 重複した読み出しの削減が比べる番地と幅 (バイト数)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Read {
    /// 番地。
    pub addr: Value,
    /// バイト数。
    pub bytes: u32,
}

/// 転送に使う書き込み: 番地とバイト数と、32 ビットの欄ごとの値 (下位から。一語の書き込みは先頭の一つ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Written {
    /// 番地。
    pub addr: Value,
    /// バイト数。
    pub bytes: u32,
    /// 32 ビットの欄ごとの書く値 (下位から。先頭の `bytes` / 4 個 (切り上げ) だけが有効)。
    pub lanes: [Value; 4],
}

/// 転送に使う読み出しの形 (一語の読み出しは [`Action::read`] が返す)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wide {
    /// 広い読み出し (一つのアクセスとして読むか失敗する。値は返さず、欄の読み出しが続く)。
    Load {
        /// 番地。
        addr: Value,
        /// バイト数。
        bytes: u32,
    },
    /// 広い読み出しの 32 ビットの欄の読み出し (失敗しない)。
    Lane {
        /// 広い読み出しの作用の番号。
        of: EffectId,
        /// 欄 (下位から)。
        lane: u8,
    },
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
    /// 前の書き込みの値で置き換えてよい書き込みなら、その番地と幅と欄の値 (実装が決めなければ転送しない)。
    ///
    /// # 契約
    /// - 拒む: 転送に使えない作用なら `None`
    /// - 後: 前の書き込みの値で置き換えてよい書き込みなら、その番地と幅と欄の値 @test(forwarded_loads_match_the_reference)
    fn written(self) -> Option<Written> {
        None
    }
    /// 前の書き込みの値で置き換えてよい広い読み出しか欄の読み出しなら、その形 (実装が決めなければ転送しない)。
    ///
    /// # 契約
    /// - 拒む: 広い読み出しでも欄の読み出しでもない作用なら `None`
    /// - 後: 広い読み出しか欄の読み出しなら、その形 @test(forwarded_loads_match_the_reference)
    fn wide_read(self) -> Option<Wide> {
        None
    }
    /// 命令 `effects` (作用の列) と、ブロックの全ての作用の並びの約束 (書く作用の後に置けるもの、欄の読み出しが指す
    /// 広い読み出し、混ぜられない作用) が成り立つか。実装が決めなければ、書く作用が命令の最後の一つだけという約束。
    ///
    /// # 契約
    /// - 後: 命令 `effects` (作用の列) と、ブロックの全ての作用の並びの約束 (書く作用の後に置けるもの、欄の読み出しが指す 広い読み出し、混ぜられない作用) が成り立つか @test(simplify_is_equivalent_on_random_blocks)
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
    fn loaded_bits(self) -> u32;
    /// 使う値 ([`Action::operands`] の順) のうち、`at` 番目の比べるビット。
    ///
    /// # 契約
    /// - 後: 使う値 ([`Action::operands`] の順) のうち、`at` 番目の比べるビット @test(simplify_is_equivalent_on_random_blocks)
    fn seen(self, at: usize) -> Seen;
}

/// メモリへ書く作用が、どの命令でも最後の作用だけか (書いた後に命令が止まらない)。
///
/// # 契約
/// - 後: 全ての命令で、最後でない作用がメモリへ書かないか @test(x64_blocks_and_their_rewrites_match_the_reference) @test(arm64_blocks_and_their_rewrites_match_the_reference)
pub(crate) fn stores_end_instructions<'a, A: Action + 'a, I: Iterator<Item = &'a [A]>>(mut instructions: I) -> bool {
    instructions.all(|effects| !effects.iter().rev().skip(1).any(|effect| effect.writes_memory()))
}

/// 命令の後の状態 (statepoint)。
pub trait Statepoint: Copy + Debug + Eq {
    /// フラグの欄が values() に現れる位置。
    const FLAG_INDEX: usize;
    /// フラグの CPU 上の表現。
    const FLAG_LAYOUT: FlagLayout;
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

/// フラグの CPU 上の表現。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagLayout {
    /// EFLAGS/RFLAGS (下位 32 ビット、ビット 1 は 1)。
    X86,
    /// NZCV (ビット 31 から 28)。
    Arm64,
}

/// 遅延したフラグの算術とビット配置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagRecipe {
    /// x86 の演算とビット幅。CF は借りを表す。
    X86(LazyKind, u32),
    /// Arm64 の演算とビット幅。C は借りのないことを表す。
    Arm64(LazyKind, u32),
}

/// 遅延したフラグの演算: 二つの引数と前のフラグから、フラグの値を作る。
pub trait LazyFlags: Copy + Debug + Eq {
    /// 検証の問いが使う、演算とビット幅とフラグの配置。
    fn recipe(self) -> FlagRecipe;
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
    fn from_code(code: u32) -> Option<Self>;
    /// 演算が決めるフラグのビット。
    ///
    /// # 契約
    /// - 後: 演算が決めるフラグのビット @test(lazy_flags_match_the_reference_alu)
    fn defines(self) -> u32;
    /// 引数 `operands` と前のフラグ `prior` から作ったフラグ (決めないビットは前のまま)。
    ///
    /// # 契約
    /// - 後: 参照実行器の演算の後のフラグ @test(lazy_flags_match_the_reference_alu) @test(x64_blocks_and_their_rewrites_match_the_reference)
    fn flags(self, operands: sake_isa::Operands<u64>, prior: u32) -> u32;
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
