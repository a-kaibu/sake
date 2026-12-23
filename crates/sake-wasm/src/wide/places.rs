//! 64 ビットのブロックの局所変数の割り当て。
//!
//! 0 は引数 `budget`、1 は前の周までに実行した命令の数 (i64、[`DONE`](crate::plan::DONE))、2 から i32 の作業用が
//! [`WORDS`] 個。その後が i64 で、入口の状態の一語の欄 ([`Target::WORDS`] 個)、領域が使う [`REGION_WORDS`] 個、
//! 局所変数に置く一語の値。最後が v128 で、読むか変える入口の状態と、局所変数に置く 128 ビットの値。
//! 使わない v128 の局所変数は作らない (呼び出しのたびに 0 で埋める時間がかかる)。
//!
//! 領域のブロックは入口の状態の局所変数を共に使い、値の局所変数は同じ番号をブロックごとに使い直す ([`Room`])。

use sake_ssa::ir::{Block, Kind, Node, Value};
use sake_ssa::isa::Entry;

use super::Target;
use super::head::Head;
use crate::body::Body;

pub(super) const STATUS: u32 = 2;
pub(super) const PLACE: u32 = 3;
pub(super) const TLB: u32 = 4;
pub(super) const REGION: u32 = 5;
/// 領域を出る理由の番号 (理由が無ければ 0 のまま)。
pub(super) const CODE: u32 = 6;
/// ブロックの境の、遅延したフラグの演算の番号。
pub(super) const LAZY_OP: u32 = 7;
/// i32 の作業用の数。
const WORDS: u32 = 6;
/// 入口の状態の一語の最初の局所変数。
const ENTRY: u32 = 8;
/// 領域が使う i64 の数 (次の番地と、ブロックの境の遅延したフラグの引数二つ)。
const REGION_WORDS: u32 = 3;

/// 領域を出るときの次の番地の局所変数。
///
/// # 契約
/// - 後: 入口の状態の一語の後の番号 @test(joined_x64_programs_match_the_reference)
///
/// 篩型で絞らない: 欄の数は CPU の種類ごとの定数
#[flux_rs::spec(fn<M>() -> u32)]
pub(super) const fn next<M: Target>() -> u32 {
    ENTRY.saturating_add(M::WORDS)
}

/// ブロックの境の、遅延したフラグの引数の局所変数。
///
/// # 契約
/// - 後: [`next`] の後の二つの番号 @test(joined_x64_programs_match_the_reference)
pub(super) const fn lazy<M: Target>() -> [u32; 2] {
    [next::<M>().saturating_add(1), next::<M>().saturating_add(2)]
}

/// 局所変数の区画の大きさ。領域のブロックは、全てのブロックの分を収める一つの区画を共に使う。
#[derive(Clone, Debug)]
pub(super) struct Room {
    /// 欄の番号ごとの、局所変数に置く 128 ビットの入口の状態か。
    vectors: Vec<bool>,
    /// 局所変数に置く値の、一語と 128 ビットの数。
    values: (u32, u32),
}

impl Room {
    /// 値の区画の無い割り当て。`needs` は入口の状態の欄を読むか変えるか。
    ///
    /// # 契約
    /// - 後: `needs` の成り立つ 128 ビットの入口の状態を置く区画 @test(x64_modules_run_the_same_as_the_reference)
    pub(super) fn new<M: Target>(needs: impl Fn(M::Input) -> bool) -> Room {
        let mut vectors: Vec<bool> = (0..M::SLOTS).map(|_| false).collect();
        for input in M::Input::all().filter(|input| input.kind() == Kind::Vector && needs(*input)) {
            if let Some(slot) = usize::try_from(M::slot(input)).ok().and_then(|at| vectors.get_mut(at)) {
                *slot = true;
            }
        }
        Room { vectors, values: (0, 0) }
    }

    /// 一語と 128 ビットの値を `values` の数だけ置ける割り当て。
    ///
    /// # 契約
    /// - 後: 値の数が、今の数と `values` の大きい方 @test(x64_modules_run_the_same_as_the_reference)
    ///
    /// 篩型で絞らない: 個数はどの値でも
    #[flux_rs::spec(fn(Self, (u32, u32)) -> Self)]
    pub(super) fn with(mut self, values: (u32, u32)) -> Room {
        self.values = (self.values.0.max(values.0), self.values.1.max(values.1));
        self
    }

    /// 最初の一語の値の局所変数。
    ///
    /// # 契約
    /// - 拒む: 番号が 32 ビットに収まらなければ `None`
    /// - 後: 領域が使う一語の後の番号
    ///
    /// 篩型で絞らない: 欄の数は CPU の種類ごとの定数
    #[flux_rs::spec(fn<M>() -> Option<u32>)]
    fn first<M: Target>() -> Option<u32> {
        ENTRY.checked_add(M::WORDS)?.checked_add(REGION_WORDS)
    }

    /// 関数の本体 `code` を、この割り当ての局所変数の宣言をつけて `head` の module にする。
    ///
    /// # 契約
    /// - 拒む: 局所変数の数が 32 ビットに収まらなければ `None`
    /// - 後: `code` を本体に持つ module @test(x64_modules_run_the_same_as_the_reference)
    pub(super) fn wrap<M: Target>(&self, head: &Head, code: &Body) -> Option<Vec<u8>> {
        let entries = u32::try_from(self.vectors.iter().filter(|held| **held).count()).ok()?;
        let words = M::WORDS.checked_add(REGION_WORDS)?.checked_add(self.values.0)?;
        Some(crate::emit::wrap_with(head.bytes(), code, WORDS, false, (words, entries.checked_add(self.values.1)?), (0, 0)))
    }
}

/// 一つのブロックの局所変数の割り当て。
#[derive(Debug)]
pub(super) struct Places {
    /// 欄の番号ごとの、入口の状態の局所変数。
    entries: Vec<Option<u32>>,
    /// 値の番号ごとの局所変数。
    values: Vec<Option<u32>>,
}

impl Places {
    /// 区画 `room` の中の、ブロック `block` の割り当て。`used` は値ごとの、局所変数に置くか。
    ///
    /// # 契約
    /// - 前: `room` は `used` の値の数と、`block` の使う 128 ビットの入口の状態を含む @caller
    /// - 拒む: 数が 32 ビットに収まらなければ `None`
    /// - 後: 一語の入口の状態と、`room` の置く 128 ビットの入口の状態と、`used` の真の値に、種類ごとに続く違う番号。入口の値の番号は、その入口の状態の番号と同じ @test(x64_modules_run_the_same_as_the_reference)
    ///
    /// 篩型で絞らない: 印の長さはどの値でも (無い値は使わない)
    #[flux_rs::spec(fn<M>(&Block<M>, &[bool], &Room) -> Option<Places>)]
    pub(super) fn new<M: Target>(block: &Block<M>, used: &[bool], room: &Room) -> Option<Places> {
        let mut word = Room::first::<M>()?;
        let mut vector = word.checked_add(room.values.0)?;
        let mut entries: Vec<Option<u32>> = Vec::with_capacity(room.vectors.len());
        for (slot, held) in (0u32..).zip(&room.vectors) {
            entries.push(if slot < M::WORDS {
                Some(ENTRY.checked_add(slot)?)
            } else if *held {
                let place = vector;
                vector = vector.checked_add(1)?;
                Some(place)
            } else {
                None
            });
        }
        let mut values: Vec<Option<u32>> = Vec::with_capacity(block.nodes.len());
        for ((node, kind), used) in block.nodes.iter().zip(block.kinds()).zip(used) {
            values.push(if let Node::Input(input) = node {
                usize::try_from(M::slot(*input)).ok().and_then(|slot| entries.get(slot)).copied().flatten()
            } else if *used {
                let next = match kind {
                    Kind::Word => &mut word,
                    Kind::Vector => &mut vector,
                };
                let place = *next;
                *next = place.checked_add(1)?;
                Some(place)
            } else {
                None
            });
        }
        Some(Places { entries, values })
    }

    /// 入口の状態の欄 `slot` の局所変数。
    ///
    /// # 契約
    /// - 拒む: 局所変数に置かない欄なら `None`
    /// - 後: 欄の局所変数
    ///
    /// 篩型で絞らない: 欄の番号はどの値でも (外なら拒む)
    #[flux_rs::spec(fn(&Self, u32) -> Option<u32>)]
    pub(super) fn entry(&self, slot: u32) -> Option<u32> {
        self.entries.get(usize::try_from(slot).ok()?).copied().flatten()
    }

    /// 値 `value` の局所変数。
    ///
    /// # 契約
    /// - 拒む: 局所変数に置かない値なら `None`
    /// - 後: 値の局所変数
    ///
    /// 篩型で絞らない: 局所変数の番号は割り当てで決まる
    #[flux_rs::spec(fn(&Self, Value) -> Option<u32>)]
    pub(super) fn value(&self, value: Value) -> Option<u32> {
        self.values.get(value.index()).copied().flatten()
    }
}
