//! このモジュールの試験。

use super::*;
use sake_ssa::ir::{Effect, EffectId, Stop};

#[test]
fn load_index_matches_the_first_node_for_each_effect() {
    let block: Block = Block {
        start: 0,
        end: 0,
        nodes: vec![Node::Const(0), Node::Load(EffectId(2)), Node::Load(EffectId(0)), Node::Load(EffectId(2))],
        effects: vec![Effect::Load { addr: Value(0), width: sake_cpu::Width::W32 }; 4],
        steps: vec![],
        stop: Stop::Undecodable,
    };
    let index = loaded_nodes(&block);
    assert_eq!(index, [Some(2), None, Some(1), None]);
    assert_eq!(loaded_nodes(&Block { effects: vec![], ..block }), []);
}

#[test]
fn inline_placement_reuses_only_its_own_mark() {
    use sake_ssa::ir::{Bin, Input};
    let block: Block = Block {
        start: 0,
        end: 0,
        nodes: vec![Node::Const(1), Node::Input(Input::Reg(sake_cpu::Reg::Eax)),
            Node::Bin(Bin::Add, Value(0), Value(1)), Node::Bin(Bin::Xor, Value(2), Value(0))],
        effects: vec![],
        steps: vec![],
        stop: Stop::Undecodable,
    };
    // The shared constant is inline unless forced; the input never is.
    // A one-use bin is inline, two terminal uses force it to a local.
    let main = [true; 4];
    assert_eq!(inlined_with_uses(&block, &main, core::iter::empty(), [Value(3)].into_iter()), [true, false, true, true]);
    assert_eq!(inlined_with_uses(&block, &main, [Value(0), Value(2)].into_iter(), [Value(3), Value(3)].into_iter()), [false, false, false, false]);
    assert_eq!(inlined_with_uses(&block, &main, core::iter::empty(), [Value(2), Value(3)].into_iter()), [true, false, false, true]);
    // Many uses must not alias the forced marker, even for a constant.
    assert_eq!(inlined_with_uses(&block, &main, core::iter::empty(), core::iter::repeat_n(Value(0), 300)), [true, false, true, false]);
    assert_eq!(inlined_with_uses(&block, &main, [Value(0)].into_iter(), core::iter::repeat_n(Value(0), 300)), [false, false, true, false]);
    assert_eq!(inlined_with_uses(&block, &main, core::iter::empty(), core::iter::repeat_n(Value(2), 300)), [true, false, false, false]);
}

#[test]
fn pending_order_matches_reach_for_closed_done_sets() {
    use sake_ssa::ir::Un;
    let block: Block = Block {
        start: 0,
        end: 0,
        nodes: vec![Node::Const(0), Node::Un(Un::Ctz, Value(0)), Node::Un(Un::Clz, Value(0)),
            Node::Select(Value(0), Value(1), Value(2))],
        effects: vec![],
        steps: vec![],
        stop: Stop::Undecodable,
    };
    let mut marks = Vec::new();
    let mut order = Vec::new();
    for mask in 0..16u32 {
        let done: Vec<_> = (0..4).map(|at| mask & (1 << at) != 0).collect();
        if block.nodes.iter().zip(&done).any(|(node, is_done)| *is_done &&
            operands(*node).into_iter().flatten().any(|v| !done.get(v.index()).copied().unwrap_or(false))) {
            continue;
        }
        for roots in 0..16u32 {
            let roots = || (0..4u32).filter(|at| roots & (1 << at) != 0).map(Value);
            let mut need = alloc_flags(block.nodes.len());
            reach(&block, roots(), &mut need);
            let expected: Vec<_> = (0..block.nodes.len()).filter(|at| pending(&need, &done, *at)).collect();
            pending_order(&block, roots(), &done, &mut marks, &mut order);
            assert_eq!(order, expected);
            assert!(marks.iter().all(|mark| !mark));
        }
    }
}

