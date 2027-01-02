//! フラグの値を読むブロックの調査では、終了時の配置や局所変数の割り当ては要らない。
use sake_num::{Absent, OrAbsent as _};
use sake_ssa::ir::{Block, Node};
use sake_ssa::isa::Entry;

use super::super::{Sketch, Target, exits_reach};

/// ブロックが入口のフラグの値を読むか。調査できないブロックは読むものとする。
pub(super) fn reads<M: Target>(block: &Block<M>) -> bool {
    probe(block).absent(Absent::Declined, true)
}

/// 配置を作るときと同じ根から、入口のフラグの値が要るかだけを調べる。
/// 最後の状態と作用の根は全て exits_reach に含まれる。
/// 値の数が 32 ビットに収まらない場合は、局所変数の数による拒否も含めて全体の調査を使う。
pub(super) fn probe<M: Target>(block: &Block<M>) -> Option<bool> {
    if u32::try_from(block.nodes.len()).is_err() {
        return Sketch::new(block, None, None).map(|sketch| sketch.reads(M::Input::FLAGS));
    }
    drop(block.checked_times()?);
    block.steps.last()?;
    let count = u32::try_from(block.steps.len()).ok()?;
    let reached = exits_reach(block, None, count);
    let slot = M::slot(M::Input::FLAGS);
    Some(slot < M::SLOTS && usize::try_from(slot).is_ok() && block.nodes.iter().zip(&reached).any(|(node, marked)| {
        *marked && matches!(node, Node::Input(input) if M::slot(*input) == slot)
    }))
}
