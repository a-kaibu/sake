//! ブロックの値の置き方: どの値を本筋で計算し、どの順に計算し、どれを使う所で式のまま書くか、周を繰り返すか。
//! 32 ビットの最適化の段 ([`crate::tier`]) と 64 ビットのブロック ([`crate::wide`]) で同じもの。

use sake_ssa::ir::{Block, Node, Value};
use sake_ssa::isa::Isa;
use wasm_encoder::{BlockType, Instruction};

use crate::divide::Stack;
use crate::ops::operands;

/// 局所変数のうち、前の周までに実行した命令の数 (i64)。0 は引数 `budget`。
pub(crate) const DONE: u32 = 1;

/// 値ごとの印の表。
///
/// # 契約
/// - 後: `len` 個の偽
///
/// 篩型で絞らない: 長さはどの値でも (確保の数)
#[flux_rs::spec(fn(usize) -> Vec<bool>)]
pub(crate) fn alloc_flags(len: usize) -> Vec<bool> {
    vec![false; len]
}

/// `roots` から辿れる値。辿れる値の番号の上限 (根の番号の最大、根が無ければ 0) を返す。
///
/// # 契約
/// - 後: `roots` から辿れる値に `into` で印を付け (付けた印は消さない)、根の番号の最大 (根が無ければ 0) を返す
/// - 変える: into
///
/// 篩型で絞らない: 個数はどの値でも (辿るだけ)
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
        if !into.get(at).copied().unwrap_or(false) {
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
#[flux_rs::spec(fn(&[bool], &[bool], usize) -> bool)]
pub(crate) fn pending(need: &[bool], done: &[bool], at: usize) -> bool {
    need.get(at) == Some(&true) && done.get(at) == Some(&false)
}

/// 使う所で式のまま書く値: 定数と、本筋で一度だけ使う演算。`forced` の値 (作用が局所変数の番号で受け取る値など) は局所変数に
/// 置く。`once` は、値の定義の他に本筋の一か所で使う値 (使うたびに一度ずつ)。入口の値と読み出しの値はいつも局所変数にある。
///
/// # 契約
/// - 前: `main` の長さは値の数 @caller
/// - 後: 値ごとに、使う所で式のまま書くか: `forced` に無い定数と、`once` と合わせて本筋で一度だけ使う演算 @test(optimized_blocks_run_the_same_as_the_reference) @test(x64_modules_run_the_same_as_the_reference)
///
/// 篩型で絞らない: 切れ端はどの長さでも (調べるだけ)
#[flux_rs::spec(fn<M, O, I>(&Block<M>, &[bool], O, I) -> Vec<bool>)]
pub(crate) fn inlined<M: Isa, O: Iterator<Item = Value>, I: Iterator<Item = Value>>(block: &Block<M>, main: &[bool], once: O, forced: I) -> Vec<bool> {
    let mut uses = vec![0u8; block.nodes.len()];
    let inner = block.nodes.iter().zip(main).filter(|(_, main)| **main).flat_map(|(node, _)| operands(*node).into_iter().flatten());
    for value in inner.chain(once) {
        if let Some(slot) = uses.get_mut(value.index()) {
            *slot = slot.saturating_add(1);
        }
    }
    let mut placed = alloc_flags(block.nodes.len());
    for value in forced {
        if let Some(slot) = placed.get_mut(value.index()) {
            *slot = true;
        }
    }
    block
        .nodes
        .iter()
        .zip(uses.iter().zip(&placed))
        .map(|(node, (uses, placed))| {
            !*placed
                && match node {
                    Node::Const(_) => true,
                    Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) | Node::Packed(_) => *uses == 1,
                    Node::Input(_) | Node::Load(_) => false,
                }
        })
        .collect()
}

/// 本筋で計算する値の番号を、決まる時の順 (同じ時なら番号の順) に並べたもの。
///
/// # 契約
/// - 後: `main` の真の位置を `times` の順に並べたもの @test(optimized_blocks_run_the_same_as_the_reference) @test(x64_modules_run_the_same_as_the_reference)
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[flux_rs::spec(fn(&[bool], &[u32]) -> Vec<usize>)]
pub(crate) fn order(main: &[bool], times: &[u32]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..main.len()).filter(|at| main.get(*at).copied().unwrap_or(false)).collect();
    order.sort_by_key(|at| times.get(*at).copied().unwrap_or(u32::MAX));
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
#[flux_rs::spec(fn<S>(&mut S, u32) -> ())]
pub(crate) fn short_of<S: Stack>(stack: &mut S, count: u32) {
    stack.op(Instruction::LocalGet(0));
    stack.op(Instruction::LocalGet(DONE));
    stack.op(Instruction::I64Sub);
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

/// 周の終わりの If の中で、実行した命令の数に `count` を足して周の先頭へ戻り、If を閉じる。
///
/// # 契約
/// - 後: 前の周までの命令の数に `count` を足し、If の外の loop へ戻る命令と、If の終わりを足す @test(a_loop_to_its_own_start_runs_many_rounds_in_one_call) @test(an_x64_loop_runs_many_rounds_in_one_call)
/// - 変える: stack
///
/// 篩型で絞らない: 個数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn<S>(&mut S, u32) -> ())]
pub(crate) fn next_round<S: Stack>(stack: &mut S, count: u32) {
    stack.op(Instruction::LocalGet(DONE));
    stack.op(Instruction::I64Const(i64::from(count)));
    stack.op(Instruction::I64Add);
    stack.op(Instruction::LocalSet(DONE));
    // If の中から外の loop へ。
    stack.op(Instruction::Br(1));
    stack.op(Instruction::End);
}
