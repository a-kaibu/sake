//! ブロックの境を越えるフラグ。

use sake_ssa::demand::{FlagsWrite, flags_write};
use sake_ssa::ir::Block;
use sake_ssa::isa::Isa;

use super::{Way, inside};

/// 領域の一つのブロックの境のフラグ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Through {
    /// 入口のフラグの要るビット。
    pub(crate) need: u32,
    /// 最後のフラグの値そのものを作るか。
    pub(crate) full: bool,
    /// 領域の中の次のブロックが読む状態フラグのビット。
    pub(crate) live: u32,
}

/// ブロックごとの、入口のフラグの要るビットと、最後のフラグの値を次のブロックが読むか。`need` はブロックと、最後のフラグの値を
/// 作るかから、入口のフラグの要るビットを返し、`status` は遅延しうるビット。`guarded` は番地を確かめて移る継続先の番号で、
/// 要るビットの伝播では行き先として扱う。
///
/// # 契約
/// - 後: 領域の中のどの道でも、要るビットを入口の局所変数が持つ組: フラグを書かないブロックは次のブロックの要るビットも要り、書くブロックは次が状態フラグを読むなら値そのものを作る @test(joined_programs_match_the_reference) @test(guarded_call_continuations_keep_actual_stack_faults_flags_and_budget)
pub(crate) fn flags_through<M: Isa, N: Fn(&Block<M>, bool) -> u32, G: Fn(&Block<M>) -> I, I: IntoIterator<Item = usize>>(blocks: &[Block<M>], ways: &[Way<M::Word>], status: u32, need: N, guarded: G) -> Vec<Through> {
    let mut through: Vec<Through> = blocks.iter().map(|block| Through { need: need(block, false), full: false, live: 0 }).collect();
    loop {
        let mut changed = false;
        for (from, (block, way)) in blocks.iter().zip(ways).enumerate().rev() {
            let after = way.targets().filter_map(|target| if target == block.start() { Some(from) } else { inside(blocks, from, target) }).chain(guarded(block)).filter_map(|at| through.get(at)).fold(0, |bits, slot| bits | slot.need & status);
            let Some(slot) = through.get_mut(from) else { continue };
            let unchanged = block.steps.last().is_none_or(|last| flags_write(block, last) == FlagsWrite::Unchanged);
            let next = if unchanged {
                Through { need: slot.need | after, full: false, live: after }
            } else if after != 0 && !slot.full {
                Through { need: need(block, true), full: true, live: after }
            } else {
                Through { live: after, ..*slot }
            };
            changed |= next != *slot;
            *slot = next;
        }
        if !changed {
            return through;
        }
    }
}
