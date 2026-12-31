//! 簡約: 定数の畳み込み、恒等式、共通部分式の共有、使われない値の除去。
//!
//! 作用 (数・順・種類・幅) と statepoint の数は変えない。値の順は保ち、置き換える値はどれも
//! 元の値と同じか早い時に決まるので、[`Block::well_formed`] の約束も保つ。変換の前後の同値は
//! 試験が SMT のソルバで確かめる ([`crate::smt`])。

use alloc::vec::Vec;

use crate::ir::{Block, NodeOf};
use crate::isa::Isa;

mod divide;
#[cfg(test)]
mod tests;

pub use self::divide::{UnsignedMagic, unsigned_magic};

pub(crate) mod seen;
use self::seen::{Seen, Slot};
mod table;
use self::table::{Table};
mod sweep;
mod fused;
pub use self::fused::{SimplifyDedupe, simplify_dedupe_owned_recycling};
use self::sweep::{top, mapped_root, fold, rebuild, remap_refs, sweep, Folded};

/// 簡約したブロック。約束の成り立たないブロックは、そのまま返す。
///
/// # 契約
/// - 後: 定数の畳み込み・恒等式・共通部分式の共有・使われない値の除去をしたブロック。作用 (数・順・種類・幅) と statepoint の数は変えず、約束 (Block::well_formed) を保ち、どの入口の状態とメモリでも元と同じ値になる。約束の成り立たないブロックはそのまま @test(simplify_is_equivalent_on_random_blocks) @test(simplify_is_equivalent_on_guest_code) @test(lifted_blocks_and_their_rewrites_match_the_reference)
#[must_use]
pub fn simplify<M: Isa>(block: &Block<M>) -> Block<M> {
    if !block.well_formed() {
        return block.clone();
    }
    let Some(Folded { table, map }) = fold(block) else { return block.clone() };
    // 共有の索引はもう引かない。作用と statepoint の新しい列を確保する前にその分を返す。
    drop(table.seen);
    let len = table.nodes.len();
    let mut live = alloc::vec![false; len];
    let folded = rebuild(block, table.nodes, |value| mapped_root(&map, &mut live, value));
    sweep(folded, map, live)
}

/// 所有するブロックを簡約する。作用と statepoint の領域を使い回す。
/// # 契約
/// - 後: simplify と同じブロック (約束の成り立たないブロックもそのまま) @test(simplify_is_equivalent_on_random_blocks) @test(lifted_blocks_and_their_rewrites_match_the_reference)
#[must_use]
pub fn simplify_owned<M: Isa>(block: Block<M>) -> Block<M> {
    simplify_owned_recycling(block, None)
}

/// 所有するブロックの簡約。置き換えた古い節の領域を、次の持ち上げのため空にして返す。
/// 大きなブロックの確保領域を引きずらない (4096 節まで)。
/// # 契約
/// - 後: simplify_owned と同じブロック。簡約に成功したときだけ有界の空の領域を返す @test(recycled_nodes_do_not_change_lift_or_simplify)
#[must_use]
pub fn simplify_owned_recycling<M: Isa>(mut block: Block<M>, recycle: Option<&mut Vec<NodeOf<M>>>) -> Block<M> {
    if !block.well_formed() {
        return block;
    }
    let Some(Folded { table, map }) = fold(&block) else { return block };
    // 共有の索引はもう引かない。作用と statepoint の新しい列を確保する前にその分を返す。
    drop(table.seen);
    let mut old = core::mem::replace(&mut block.nodes, table.nodes);
    if let Some(recycle) = recycle
        && old.capacity() <= 4096
    {
        old.clear();
        *recycle = old;
    } else {
        drop(old);
    }
    let mut live = alloc::vec![false; block.nodes.len()];
    remap_refs(&mut block, |value| mapped_root(&map, &mut live, value));
    sweep(block, map, live)
}
