//! ブロックの境を越えるフラグ。

use sake_ssa::demand::{FlagsWrite, flags_write};
use sake_ssa::ir::Block;
use sake_ssa::isa::Isa;

use super::{Way, inside};

/// ブロックごとの、入口のフラグの要るビットと、最後のフラグの値を次のブロックが読むか。`need` はブロックと、最後のフラグの値を
/// 作るかから、入口のフラグの要るビットを返し、`status` は遅延しうるビット。`guarded` は番地を確かめて移る継続先の番号で、
/// 要るビットの伝播では行き先として扱う。
///
/// # 契約
/// - 後: 領域の中のどの道でも、要るビットを入口の局所変数が持つ組: フラグを書かないブロックは次のブロックの要るビットも要り、書くブロックは次が状態フラグを読むなら値そのものを作る @test(joined_programs_match_the_reference) @test(guarded_call_continuations_keep_actual_stack_faults_flags_and_budget)
pub(crate) fn flags_through<M: Isa, N: Fn(&Block<M>, bool) -> u32, G: Fn(&Block<M>) -> I, I: IntoIterator<Item = usize>>(blocks: &[Block<M>], ways: &[Way<M::Word>], status: u32, need: N, guarded: G) -> Vec<(u32, bool)> {
    let mut through: Vec<(u32, bool)> = blocks.iter().map(|block| (need(block, false), false)).collect();
    loop {
        let mut changed = false;
        for (from, (block, way)) in blocks.iter().zip(ways).enumerate().rev() {
            let after = way.targets().filter_map(|target| if target == block.start() { Some(from) } else { inside(blocks, from, target) }).chain(guarded(block)).filter_map(|at| through.get(at)).fold(0, |bits, (need, _)| bits | need & status);
            let Some(slot) = through.get_mut(from) else { continue };
            let unchanged = block.steps.last().is_none_or(|last| flags_write(block, last) == FlagsWrite::Unchanged);
            let next = if unchanged {
                (slot.0 | after, false)
            } else if after != 0 && !slot.1 {
                (need(block, true), true)
            } else {
                *slot
            };
            changed |= next != *slot;
            *slot = next;
        }
        if !changed {
            return through;
        }
    }
}
