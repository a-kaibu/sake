//! 行き先を命令で決めないブロックの終わりで、番地を比べて領域の中で移る所。

use sake_isa::Addr64;
use sake_ssa::ir::Block;
use sake_ssa::isa::Word;
use wasm_encoder::Instruction;

use super::super::Target;
use super::super::places::next;
use super::super::writer::Writer;
use crate::ways::{self, Order};

/// ブロック `from` が番地を比べて移る、`blocks` の中の (番地, 番号)。`guards` は (ブロックの先頭, 行き先の番地) の組。
///
/// # 契約
/// - 後: 入口か `from` より後のブロックだけ (前への `br` と `loop` の頭で書ける) @test(a_wide_indirect_call_loop_is_one_module)
pub(super) fn guarded<M: Target>(blocks: &[Block<M>], guards: &[(Addr64, Addr64)], from: &Block<M>) -> Vec<(u64, usize)> {
    // 番号を数える繰り返しは、Flux が読める形にする。
    let mut index = None;
    let mut found: Vec<(u64, usize)> = Vec::new();
    for (at, block) in blocks.iter().enumerate() {
        if block.start() == from.start() {
            index = Some(at);
        }
    }
    let Some(index) = index else { return found };
    for (start, target) in guards {
        if start.get() != from.start().long() {
            continue;
        }
        for (at, block) in blocks.iter().enumerate() {
            if block.start().long() == target.get() && (at == 0 || at > index) {
                found.push((target.get(), at));
            }
        }
    }
    found
}

/// ブロック番号 `at` のブロックが番地を比べて移る先は、入口だけか (そうでなければ末尾へ書けない)。
pub(super) fn stays<M: Target>(blocks: &[Block<M>], guards: &[(Addr64, Addr64)], at: usize) -> bool {
    let Some(block) = blocks.get(at) else { return false };
    for (_, to) in guarded(blocks, guards, block) {
        if to != 0 {
            return false;
        }
    }
    true
}

/// 次の番地を積んだまま、`targets` のどれかと等しければそのブロックへ移る。次の番地は積んだまま残り、局所変数にも置く。
///
/// # 契約
/// - 前: 次の番地を積んである @caller
/// - 後: 積んである値を変えない命令を足す @test(a_wide_indirect_call_loop_is_one_module)
pub(super) fn compare<M: Target>(writer: &mut Writer<'_, M>, targets: &[(u64, usize)], blocks: usize, order: Order) {
    if targets.is_empty() {
        return;
    }
    writer.op(Instruction::LocalTee(next::<M>()));
    for (target, to) in targets {
        writer.op(Instruction::LocalGet(next::<M>()));
        writer.op(Instruction::I64Const(target.cast_signed()));
        writer.op(Instruction::I64Eq);
        let br = ways::label(writer, ways::level(blocks, *to, order));
        writer.op(Instruction::BrIf(br));
    }
}
