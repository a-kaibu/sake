//! ブロックの値の置き方: どの値を本筋で計算し、どの順に計算し、どれを使う所で式のまま書くか、周を繰り返すか。
//! 32 ビットの最適化の段 ([`crate::tier`]) と 64 ビットのブロック ([`crate::wide`]) で同じもの。

use sake_num::{Absent, OrAbsent as _};
use sake_ssa::ir::{Block, Node, Value};
use sake_ssa::isa::Isa;
use wasm_encoder::{BlockType, Instruction};

use crate::divide::Stack;
use crate::ops::operands;

/// 局所変数のうち、前の周までに実行した命令の数 (i64)。0 は引数 `budget`。
pub(crate) const DONE: u32 = 1;

/// 等値比較の一方が 0 なら、Wasm の eqz だけで比較できる残りの値。
pub(crate) fn equal_zero<M: Isa>(block: &Block<M>, a: Value, b: Value) -> Option<Value> {
    if matches!(block.node(b), Some(Node::Const(k)) if k == M::Word::from(0)) {
        Some(a)
    } else if matches!(block.node(a), Some(Node::Const(k)) if k == M::Word::from(0)) {
        Some(b)
    } else {
        None
    }
}

/// 値ごとの印の表。
pub(crate) fn alloc_flags(len: usize) -> Vec<bool> {
    vec![false; len]
}

/// 作用の番号から、その読み出しの値の番号を一度で索引にする。
/// 検査を通ったブロックは同じ作用の値を二つ持たないが、最初の値を採る規則は保つ。
pub(crate) fn loaded_nodes<M: Isa>(block: &Block<M>) -> Vec<Option<usize>> {
    let mut loaded = vec![None; block.effects.len()];
    if !loaded.is_empty() {
        for (at, node) in block.nodes.iter().enumerate() {
            if let Node::Load(k) = node
                && let Some(slot) = loaded.get_mut(k.index())
                && slot.is_none()
            {
                *slot = Some(at);
            }
        }
    }
    loaded
}

/// `roots` から辿れる値。辿れる値の番号の上限 (根の番号の最大、根が無ければ 0) を返す。
#[flux_rs::spec(fn<M, I>(&Block<M>, I, &mut [bool]) -> usize)]
pub(crate) fn reach<M: Isa, I: Iterator<Item = Value>>(block: &Block<M>, roots: I, into: &mut [bool]) -> usize {
    let mut top = 0usize;
    for root in roots {
        if let Some(slot) = into.get_mut(root.index()) {
            *slot = true;
            top = top.max(root.index());
        }
    }
    for at in (0..=top).rev() {
        if !into.get(at).copied().absent(Absent::PastEnd, false) {
            continue;
        }
        let Some(node) = block.node_at(at) else { continue };
        for operand in operands(node).into_iter().flatten() {
            if let Some(slot) = into.get_mut(operand.index()) {
                *slot = true;
            }
        }
    }
    top
}

/// 要る値 (`need`) のうち、本筋でまだ計算していない (`done` が偽の) `at` 番の値か。
///
/// # 契約
/// - 後: `need` の `at` 番が真で、`done` の `at` 番が偽なら真 (範囲の外は偽) @test(optimized_blocks_run_the_same_as_the_reference) @test(x64_modules_run_the_same_as_the_reference)
///
/// 篩型で絞らない: 位置はどの値でも (外なら偽)
#[cfg(test)]
pub(crate) fn pending(need: &[bool], done: &[bool], at: usize) -> bool {
    need.get(at) == Some(&true) && done.get(at) == Some(&false)
}

/// 本筋で計算していない値だけを辿り、番号の順 (使う値が先) に並べる。
/// 本筋は時と番号の順で計算するので、done の値のオペランドも done。
/// 作用が作った読み出しの値にはオペランドがない。抜け道で計算した値は done に入れない。
pub(crate) fn pending_order<M: Isa, I: Iterator<Item = Value>>(block: &Block<M>, roots: I, done: &[bool], marks: &mut Vec<bool>, order: &mut Vec<usize>) {
    order.clear();
    marks.resize(block.nodes.len(), false);
    for root in roots {
        mark_pending(root, done, marks, order);
    }
    let mut next = 0usize;
    while let Some(at) = order.get(next).copied() {
        if let Some(node) = block.node_at(at) {
            for operand in operands(node).into_iter().flatten() {
                mark_pending(operand, done, marks, order);
            }
        }
        next = next.saturating_add(1);
    }
    // 番号は前の値しか使わない。次の抜け道に印を残さない。
    order.sort_unstable();
    for at in order.iter().copied() {
        if let Some(mark) = marks.get_mut(at) {
            *mark = false;
        }
    }
}

fn mark_pending(value: Value, done: &[bool], marks: &mut [bool], order: &mut Vec<usize>) {
    let at = value.index();
    if done.get(at) == Some(&false)
        && let Some(mark) = marks.get_mut(at)
        && !*mark
    {
        *mark = true;
        order.push(at);
    }
}

/// 使う所で式のまま書く値: 定数と、本筋で一度だけ使う演算。`forced` の値 (作用が局所変数の番号で受け取る値、最後の
/// statepoint を書くのに要る値) は局所変数に置く。入口の値と読み出しの値はいつも局所変数にある。
///
/// # 契約
/// - 前: `main` の長さは値の数 @caller
/// - 後: 値ごとに、使う所で式のまま書くか: `forced` に無い定数と、本筋で一度だけ使う演算 @test(optimized_blocks_run_the_same_as_the_reference) @test(x64_modules_run_the_same_as_the_reference)
///
/// 篩型で絞らない: 切れ端はどの長さでも (調べるだけ)
pub(crate) fn inlined<M: Isa, I: Iterator<Item = Value>>(block: &Block<M>, main: &[bool], forced: I) -> Vec<bool> {
    inlined_with_uses(block, main, forced, core::iter::empty())
}

/// 最後に式のまま読める根も一つの使用として数える。作用の局所変数と周の根は従来通り forced に置く。
pub(crate) fn inlined_with_uses<M: Isa, I: Iterator<Item = Value>, U: Iterator<Item = Value>>(block: &Block<M>, main: &[bool], forced: I, consumed: U) -> Vec<bool> {
    let uses = vec![0u8; block.nodes.len()];
    inlined_with_counts(block, main, forced, consumed, uses)
}

/// 使用回数の表に、値のもう一つの使い道を記録する。二回以上は区別しない。
#[flux_rs::spec(fn(&mut [u8], Value) -> ())]
pub(crate) fn count_inline_use(uses: &mut [u8], value: Value) {
    if let Some(slot) = uses.get_mut(value.index()) {
        *slot = slot.saturating_add(1).min(2);
    }
}

/// 抜け道の使用回数を既に数えた表を、そのまま本筋の配置に使う。
/// 表は値ごとに 0, 1, 2 (二回以上) の印を持つ。
pub(crate) fn inlined_with_counts<M: Isa, I: Iterator<Item = Value>, U: Iterator<Item = Value>>(block: &Block<M>, main: &[bool], forced: I, consumed: U, mut uses: Vec<u8>) -> Vec<bool> {
    // 0, 1, 2 (two or more uses), or 3 (forced into a local).
    // A count above one never affects the decision.
    const FORCED: u8 = 3;
    for (node, _) in block.nodes.iter().zip(main).filter(|(_, main)| **main) {
        for operand in operands(*node).into_iter().flatten() {
            count_inline_use(&mut uses, operand);
        }
    }
    for value in consumed {
        count_inline_use(&mut uses, value);
    }
    for value in forced {
        if let Some(slot) = uses.get_mut(value.index()) {
            *slot = FORCED;
        }
    }
    // Vec<u8> and Vec<bool> have the same element layout. The consuming
    // iterator can reuse the table for the resulting decisions.
    uses.into_iter().zip(&block.nodes).map(|(uses, node)| {
        uses != FORCED && match node {
            Node::Const(_) => true,
            Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) | Node::Packed(_) => uses == 1,
            Node::Input(_) | Node::Load(_) => false,
        }
    }).collect()
}

/// 本筋で計算する値の番号を、決まる時の順 (同じ時なら番号の順) に並べたもの。
///
/// # 契約
/// - 後: `main` の真の位置を `times` の順に並べたもの @test(optimized_blocks_run_the_same_as_the_reference) @test(x64_modules_run_the_same_as_the_reference)
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
pub(crate) fn order(main: &[bool], times: &[u32]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..main.len()).filter(|at| main.get(*at).copied().absent(Absent::PastEnd, false)).collect();
    order.sort_by_key(|at| times.get(*at).copied().absent(Absent::PastEnd, u32::MAX));
    order
}

/// 最後の命令の後の番地 `next` が、ブロックの先頭になりうるか。
///
/// # 契約
/// - 後: `next` が先頭と違う定数 (または先頭と違う定数どうしの選択) なら偽、他は真 @test(a_loop_to_its_own_start_runs_many_rounds_in_one_call) @test(an_x64_loop_runs_many_rounds_in_one_call)
pub(crate) fn repeats<M: Isa>(block: &Block<M>, next: Value) -> bool {
    let start = block.start();
    let other = |value: Value| matches!(block.node(value), Some(Node::Const(k)) if k != start);
    match block.node(next) {
        Some(Node::Const(k)) => k == start,
        Some(Node::Select(_, a, b)) => !(other(a) && other(b)),
        Some(Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Wide(..) | Node::Packed(_)) | None => true,
    }
}

/// 周の入口: 残りの実行量が、周の命令の数 `count` より少ないかの i32 を積む (命令ごとに実行量を確かめて、その statepoint の状態を
/// 書き戻す抜け道を作らない)。
///
/// # 契約
/// - 後: `budget` − 前の周までの命令の数 が `count` より小さければ 1、他は 0 を積む命令を足す @test(optimized_blocks_run_the_same_as_the_reference) @test(x64_modules_run_the_same_as_the_reference)
/// - 変える: stack
///
/// 篩型で絞らない: 個数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn<S>(&mut S, u32, bool) -> ())]
pub(crate) fn short_of<S: Stack>(stack: &mut S, count: u32, accumulated: bool) {
    stack.op(Instruction::LocalGet(0));
    if accumulated {
        stack.op(Instruction::LocalGet(DONE));
        stack.op(Instruction::I64Sub);
    }
    stack.op(Instruction::I64Const(i64::from(count)));
    stack.op(Instruction::I64LtU);
}

/// 周の終わり: スタックの上の i32 (次の番地が先頭か) が真で、実行量がもう一周の後にも残っていれば入る If を開く。
///
/// # 契約
/// - 後: スタックの上の i32 と、`budget` が前の周までの命令の数と `count` の和より大きいことの、両方が真なら入る If を足す @test(a_loop_to_its_own_start_runs_many_rounds_in_one_call) @test(an_x64_loop_runs_many_rounds_in_one_call)
/// - 変える: stack
///
/// 篩型で絞らない: 個数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn<S>(&mut S, u32) -> ())]
pub(crate) fn if_repeating<S: Stack>(stack: &mut S, count: u32) {
    stack.op(Instruction::LocalGet(0));
    stack.op(Instruction::LocalGet(DONE));
    stack.op(Instruction::I64Const(i64::from(count)));
    stack.op(Instruction::I64Add);
    stack.op(Instruction::I64GtU);
    stack.op(Instruction::I32And);
    stack.op(Instruction::If(BlockType::Empty));
}

/// 実行した命令の数へ `count` を足す。
pub(crate) fn count_steps<S: Stack>(stack: &mut S, count: u32) {
    if count == 0 {
        return;
    }
    stack.op(Instruction::LocalGet(DONE));
    stack.op(Instruction::I64Const(i64::from(count)));
    stack.op(Instruction::I64Add);
    stack.op(Instruction::LocalSet(DONE));
}

/// 周の終わりの If の中で、実行した命令の数に `count` を足して周の先頭へ戻り、If を閉じる。
///
/// # 契約
/// - 後: 前の周までの命令の数に `count` を足し、If の外の loop へ戻る命令と、If の終わりを足す @test(a_loop_to_its_own_start_runs_many_rounds_in_one_call) @test(an_x64_loop_runs_many_rounds_in_one_call)
/// - 変える: stack
///
/// 篩型で絞らない: 個数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn<S>(&mut S, u32) -> ())]
pub(crate) fn next_round<S: Stack>(stack: &mut S, count: u32) {
    count_steps(stack, count);
    // If の中から外の loop へ。
    stack.op(Instruction::Br(1));
    stack.op(Instruction::End);
}


#[cfg(test)]
mod tests {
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

}
