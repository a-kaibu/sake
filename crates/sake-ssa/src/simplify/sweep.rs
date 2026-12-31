//! 定数の畳み込み、値の番号の付け替え、使わない値の取り除き。

use alloc::vec::Vec;
use sake_num::{Absent, OrAbsent as _};
use crate::ir::{Block, Lanes, Node, NodeOf, Step, Value};
use crate::isa::{Action, Isa, Statepoint, Word, amount};
use super::{Seen, Table};

/// 定数 `k` だけ右へずらすと最上位のビットだけが残るか。
pub(super) fn top<W: Word>(k: W) -> bool {
    amount(k) == W::BITS.wrapping_sub(1)
}

/// 既に処理した値の新しい番号。
pub(super) fn mapped(map: &[Value], value: Value) -> Value {
    map.get(value.index()).copied().absent(Absent::PastEnd, value)
}

/// fold の番号に置き換えるとき、作用と statepoint の値を生きた値として控える。
pub(super) fn mapped_root(map: &[Value], live: &mut [bool], value: Value) -> Value {
    let root = mapped(map, value);
    if let Some(slot) = live.get_mut(root.index()) {
        *slot = true;
    }
    root
}

/// fold が作った共有の表と、元の値から新しい値への番号。
pub(super) struct Folded<M: Isa> {
    pub(super) table: Table<M::Word, M::Input, M::Lanes>,
    pub(super) map: Vec<Value>,
}

/// 前から一度だけ見て、畳み込み・恒等式・共有を行う。
pub(super) fn fold<M: Isa>(block: &Block<M>) -> Option<Folded<M>> {
    let mut table = Table { nodes: Vec::with_capacity(block.nodes.len()), reached: Vec::with_capacity(block.nodes.len()), seen: Seen::with_room(block.nodes.len()), zero: None, one: None, full: false };
    let mut map: Vec<Value> = Vec::with_capacity(block.nodes.len());
    for node in &block.nodes {
        let value = match *node {
            Node::Const(_) | Node::Input(_) => table.add(*node),
            Node::Load(effect) => {
                let value = table.add(*node);
                // 作用が返す値は Action::loaded_bits の幅から 0 で広げられる (SMT の読み出しも同じ)。
                let bits = block.effects.get(effect.index()).map(|effect| effect.loaded_bits()).absent(Absent::PastEnd, M::Word::BITS);
                let mask = if bits == 0 {
                    M::Word::from(0)
                } else if bits < M::Word::BITS {
                    M::Word::MAX.wrapping_shr(M::Word::BITS.saturating_sub(bits))
                } else {
                    M::Word::MAX
                };
                if let Some(reached) = table.reached.get_mut(value.index()) {
                    *reached = mask;
                }
                value
            }
            Node::Bin(op, a, b) => table.bin(op, mapped(&map, a), mapped(&map, b)),
            Node::Un(op, a) => table.un(op, mapped(&map, a)),
            Node::Select(c, a, b) => table.select(mapped(&map, c), mapped(&map, a), mapped(&map, b)),
            Node::Wide(op, hi, lo, divisor) => table.wide(op, mapped(&map, hi), mapped(&map, lo), mapped(&map, divisor)),
            Node::Packed(op) => table.packed(op.map(|value| mapped(&map, value))),
        };
        map.push(value);
    }
    if table.full {
        return None;
    }
    Some(Folded { table, map })
}

/// 作用と statepoint の値を `map` で置き換えたブロック。
pub(super) fn rebuild<M: Isa>(block: &Block<M>, nodes: Vec<NodeOf<M>>, mut map: impl FnMut(Value) -> Value) -> Block<M> {
    let effects = block.effects.iter().map(|effect| effect.map(&mut map)).collect();
    let steps = block.steps.iter().map(|step| Step { after: step.after.map(&mut map), lazy: step.lazy.map(|lazy| lazy.map(&mut map)), ..*step }).collect();
    Block { start: block.start, end: block.end, nodes, effects, steps, stop: block.stop }
}

/// 既に確保した作用と statepoint の値を番号表で置き換える。
pub(super) fn remap_refs<M: Isa>(block: &mut Block<M>, mut map: impl FnMut(Value) -> Value) {
    for effect in &mut block.effects {
        *effect = effect.map(&mut map);
    }
    for step in &mut block.steps {
        step.after = step.after.map(&mut map);
        step.lazy = step.lazy.map(|lazy| lazy.map(&mut map));
    }
}

/// 作用と statepoint から辿れない値を除く。fold の番号を付けたときに控えた根を使う。
pub(super) fn sweep<M: Isa>(mut block: Block<M>, mut map: Vec<Value>, mut live: Vec<bool>) -> Block<M> {
    for at in (0..block.nodes.len()).rev() {
        if !live.get(at).copied().absent(Absent::PastEnd, false) {
            continue;
        }
        let operands = match block.nodes.get(at).copied() {
            Some(Node::Bin(_, a, b)) => [Some(a), Some(b), None],
            Some(Node::Un(_, a)) => [Some(a), None, None],
            Some(Node::Select(c, a, b) | Node::Wide(_, c, a, b)) => [Some(c), Some(a), Some(b)],
            Some(Node::Packed(op)) => op.operands(),
            Some(Node::Const(_) | Node::Input(_) | Node::Load(_)) | None => [None, None, None],
        };
        for operand in operands.into_iter().flatten() {
            if let Some(slot) = live.get_mut(operand.index()) {
                *slot = true;
            }
        }
    }
    // fold の番号表は役目を終えたので、同じ領域を新しい番号に使う。
    map.clear();
    map.reserve(block.nodes.len());
    let (mut at, mut next) = (0usize, 0u32);
    // fold が作った領域をそのまま詰める。残す値の番号を先に記録してから、その値の参照を直す。
    // 番号は前から順なので、参照先の新しい番号は必ず既に表にある。
    block.nodes.retain_mut(|node| {
        let keep = live.get(at).copied().absent(Absent::PastEnd, false);
        at = at.saturating_add(1);
        map.push(Value(next));
        if keep {
            *node = match *node {
                Node::Const(_) | Node::Input(_) | Node::Load(_) => *node,
                Node::Bin(op, a, b) => Node::Bin(op, mapped(&map, a), mapped(&map, b)),
                Node::Un(op, a) => Node::Un(op, mapped(&map, a)),
                Node::Select(c, a, b) => Node::Select(mapped(&map, c), mapped(&map, a), mapped(&map, b)),
                Node::Wide(op, hi, lo, divisor) => Node::Wide(op, mapped(&map, hi), mapped(&map, lo), mapped(&map, divisor)),
                Node::Packed(op) => Node::Packed(op.map(|value| mapped(&map, value))),
            };
            next = next.saturating_add(1);
        }
        keep
    });
    remap_refs(&mut block, |value| mapped(&map, value));
    block
}
