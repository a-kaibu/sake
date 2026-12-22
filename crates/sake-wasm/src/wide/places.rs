//! 64 ビットのブロックの局所変数の割り当て。
//!
//! 0 は引数 `budget`、1 は前の周までに実行した命令の数 (i64、[`DONE`](crate::plan::DONE))、2 から i32 の作業用が
//! [`WORDS`] 個。その後が i64 で、入口の状態の一語の欄 ([`Target::WORDS`] 個)、周の入口の遅延したフラグの引数が二つ、
//! 局所変数に置く一語の値。最後が v128 で、読むか変える入口の状態と、局所変数に置く 128 ビットの値。
//! 使わない v128 の局所変数は作らない (呼び出しのたびに 0 で埋める時間がかかる)。

use sake_ssa::ir::{Block, Kind, Node, Value};
use sake_ssa::isa::Entry;

use super::Target;

pub(super) const STATUS: u32 = 2;
pub(super) const PLACE: u32 = 3;
pub(super) const TLB: u32 = 4;
pub(super) const REGION: u32 = 5;
/// i32 の作業用の数。
pub(super) const WORDS: u32 = 4;
/// 入口の状態の一語の最初の局所変数。
const ENTRY: u32 = 6;

/// 局所変数の割り当て。
#[derive(Debug)]
pub(super) struct Places {
    /// 欄の番号ごとの、入口の状態の局所変数。
    entries: Vec<Option<u32>>,
    /// 値の番号ごとの局所変数。
    values: Vec<Option<u32>>,
    /// 遅延したフラグの引数の、周の入口の局所変数。
    pub(super) closing: [u32; 2],
    /// i64 と v128 の数 (引数と [`DONE`](crate::plan::DONE) の他)。
    pub(super) counts: (u32, u32),
}

impl Places {
    /// ブロック `block` の割り当て。`used` は値ごとの、局所変数に置くか、`needs` は入口の状態の欄を読むか変えるか。
    ///
    /// # 契約
    /// - 拒む: 数が 32 ビットに収まらなければ `None`
    /// - 後: 一語の入口の状態と、`needs` の成り立つ 128 ビットの入口の状態と、`used` の真の値に、種類ごとに続く違う番号。入口の値の番号は、その入口の状態の番号と同じ @test(x64_modules_run_the_same_as_the_reference)
    ///
    /// 篩型で絞らない: 印の長さはどの値でも (無い値は使わない)
    #[flux_rs::spec(fn<M, N>(&Block<M>, &[bool], N) -> Option<Places>)]
    pub(super) fn new<M: Target, N: Fn(M::Input) -> bool>(block: &Block<M>, used: &[bool], needs: N) -> Option<Places> {
        let first = ENTRY.checked_add(M::WORDS)?;
        let closing = [first, first.checked_add(1)?];
        let mut words = first.checked_add(2)?;
        let kinds = block.kinds();
        let mut values: Vec<Option<u32>> = Vec::with_capacity(kinds.len());
        for ((node, kind), used) in block.nodes.iter().zip(&kinds).zip(used) {
            let word = *used && *kind == Kind::Word && !matches!(node, Node::Input(_));
            values.push(word.then_some(words));
            words = words.checked_add(u32::from(word))?;
        }
        let mut next = words;
        let mut entries: Vec<Option<u32>> = vec![None; usize::try_from(M::SLOTS).ok()?];
        for input in M::Input::all() {
            let slot = M::slot(input);
            let place = match input.kind() {
                Kind::Word => Some(ENTRY.checked_add(slot)?),
                Kind::Vector if needs(input) => {
                    let place = next;
                    next = next.checked_add(1)?;
                    Some(place)
                }
                Kind::Vector => None,
            };
            *entries.get_mut(usize::try_from(slot).ok()?)? = place;
        }
        for (at, ((node, kind), used)) in block.nodes.iter().zip(&kinds).zip(used).enumerate() {
            let place = values.get_mut(at)?;
            if let Node::Input(input) = node {
                *place = usize::try_from(M::slot(*input)).ok().and_then(|slot| entries.get(slot)).copied().flatten();
            } else if *used && *kind == Kind::Vector {
                *place = Some(next);
                next = next.checked_add(1)?;
            }
        }
        Some(Places { entries, values, closing, counts: (words.checked_sub(ENTRY)?, next.checked_sub(words)?) })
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
