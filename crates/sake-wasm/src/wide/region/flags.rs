//! フラグの伝播の調査では、終了時の配置や局所変数の割り当ては要らない。
use sake_num::{Absent, OrAbsent as _};
use sake_ssa::demand::materialized_uses;
use sake_ssa::ir::{Block, Node};
use sake_ssa::isa::Entry;

use super::super::{Sketch, Target, exits_reach};
use crate::plan::reach;

/// 領域の伝播に使う値。調査できないブロックは従来と同じくフラグを要るものとする。
pub(super) fn need<M: Target>(block: &Block<M>, full: bool) -> u32 {
    probe(block, full).map(u32::from).absent(Absent::Declined, 1)
}

/// 配置を作るときと同じ根から、入口のフラグが要るかだけを調べる。
/// 最後の状態と作用の根は全て exits_reach に含まれる。値そのもののフラグが要るときだけ根を足す。
/// 値の数が 32 ビットに収まらない場合は、局所変数の数による拒否も含めて従来の調査を使う。
pub(super) fn probe<M: Target>(block: &Block<M>, full: bool) -> Option<bool> {
    if u32::try_from(block.nodes.len()).is_err() {
        return Sketch::new(block, None, full, None).map(|sketch| sketch.reads(M::Input::FLAGS));
    }
    drop(block.checked_times()?);
    let last = block.steps.last()?;
    let count = u32::try_from(block.steps.len()).ok()?;
    let mut reached = exits_reach(block, None, count);
    if full {
        reach(block, materialized_uses(block, last).into_iter().flatten().map(|(value, _)| value), &mut reached);
    }
    let slot = M::slot(M::Input::FLAGS);
    Some(slot < M::SLOTS && usize::try_from(slot).is_ok() && block.nodes.iter().zip(&reached).any(|(node, marked)| {
        *marked && matches!(node, Node::Input(input) if M::slot(*input) == slot)
    }))
}
