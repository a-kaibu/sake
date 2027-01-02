//! 64 ビットのブロックの `env.compute` の関数の本体: 遅延した x86-64 のフラグは Wasm の中で作り、他の番号は
//! ホストの `jit_wide_compute` に渡す。
//!
//! 式は sake-ssa の [`sake_ssa::x64::lazy::materialize`] (持ち上げと同じ式) をそのまま Wasm にしたもの。32 ビットの
//! [`crate::flags`] と同じく、build.rs が `#[path]` でこのファイルを使ってビルドのときに本体のバイト列を作る。

use sake_num::Clamped;
use sake_ssa::ir::{Node, Un, Value};
use sake_ssa::x64::{Block, Input};
use wasm_encoder::{BlockType, Function, Instruction, ValType};

/// フラグを作る番号に足す数 ([`crate::wide::Far::Flags`] の番号。試験が確かめる)。
pub const FLAGS_BASE: u32 = 64;
/// 受け口の module の中の、ホストの `jit_wide_compute` の関数の番号。
pub const HOST: u32 = 1;
/// x86-64 の遅延したフラグの演算の番号は 1 からこの数まで。
pub const OPS: u32 = 64;

/// 引数の局所変数: 番号・a・b・前の RFLAGS。
const CODE: u32 = 0;
const A: u32 = 1;
const B: u32 = 2;
const PRIOR: u32 = 3;
/// 二度以上使う値を置く最初の局所変数。
const VALUES: u32 = 4;
/// 二度以上使う値を置く局所変数の数の上限 (どの演算の式もこれ以下。試験が確かめる)。
pub const MAX_VALUES: u32 = 8;

/// `compute(code, a, b, c)`: `code` が遅延したフラグの番号 ([`FLAGS_BASE`] + 演算の番号) なら式を計算し、他は
/// ホストを呼ぶ。
///
/// # 契約
/// - 後: フラグの番号なら `LazyOp::apply` と同じ値、他の番号はホストの答え @test(the_wide_flags_function_matches_lazy_apply_for_every_op)
#[must_use]
pub fn function() -> Function {
    let mut body = Function::new([(MAX_VALUES, ValType::I64)]);
    // 一番外はホストを呼ぶ所への出口、その内に演算の番号ごとのブロック。
    for _ in 0..=OPS {
        body.instruction(&Instruction::Block(BlockType::Empty));
    }
    body.instruction(&Instruction::LocalGet(CODE));
    body.instruction(&Instruction::I32Const(FLAGS_BASE.saturating_add(1).cast_signed()));
    body.instruction(&Instruction::I32Sub);
    let targets: Vec<u32> = (0..OPS).collect();
    body.instruction(&Instruction::BrTable(targets.into(), OPS));
    for code in 1..=OPS {
        body.instruction(&Instruction::End);
        if !case(&mut body, code) {
            body.instruction(&Instruction::Unreachable);
        }
        body.instruction(&Instruction::Return);
    }
    body.instruction(&Instruction::End);
    for local in [CODE, A, B, PRIOR] {
        body.instruction(&Instruction::LocalGet(local));
    }
    body.instruction(&Instruction::Call(HOST));
    body.instruction(&Instruction::End);
    body
}

/// 演算の番号 `code` の式を計算して、値を積む。知らない番号なら何も積まずに `false`。
fn case(body: &mut Function, code: u32) -> bool {
    sake_ssa::x64::lazy::materialize_code(code).is_some_and(|block| emit(body, &block))
}

/// 式のブロック `block` の statepoint の RFLAGS を計算して、値を積む。置けない式なら何も積まずに `false`。
/// ([`case`] が持っているブロックの欄を直接読むと Flux が止まるので、借りて読む。)
fn emit(body: &mut Function, block: &Block) -> bool {
    let Some(result) = block.steps.last().map(|step| step.after().flags) else { return false };
    let Some(slots) = crate::ops::placement(&block.nodes, result) else { return false };
    if u32::clamped(slots.iter().flatten().count()) > MAX_VALUES {
        return false;
    }
    for (at, slot) in (0u32..).zip(&slots) {
        if let Some(slot) = slot {
            expression(body, block, &slots, Value(at), true);
            body.instruction(&Instruction::LocalSet(VALUES.saturating_add(*slot)));
        }
    }
    expression(body, block, &slots, result, true);
    true
}

/// 式の値 `value` を積む: 局所変数に置いた値は (`top` で計算するときを除いて) 読み、他は式のまま書く。
fn expression(body: &mut Function, block: &Block, slots: &[Option<u32>], value: Value, top: bool) {
    if !top && let Some(slot) = slots.get(value.index()).copied().flatten() {
        body.instruction(&Instruction::LocalGet(VALUES.saturating_add(slot)));
        return;
    }
    let Some(node) = block.node(value) else {
        body.instruction(&Instruction::Unreachable);
        return;
    };
    match node {
        Node::Const(k) => {
            body.instruction(&Instruction::I64Const(k.cast_signed()));
        }
        Node::Input(Input::Reg(reg)) if reg == sake_ssa::x64::lazy::A => {
            body.instruction(&Instruction::LocalGet(A));
        }
        Node::Input(Input::Reg(reg)) if reg == sake_ssa::x64::lazy::B => {
            body.instruction(&Instruction::LocalGet(B));
        }
        Node::Input(Input::Flags) => {
            body.instruction(&Instruction::LocalGet(PRIOR));
        }
        // 式は a・b・前の RFLAGS だけを使い、記憶を読まず、割らず、128 ビットの値を作らない。
        Node::Input(Input::Reg(_) | Input::FsBase | Input::GsBase | Input::Mxcsr | Input::Xmm(_)) | Node::Load(_) | Node::Wide(..) | Node::Packed(_) => {
            body.instruction(&Instruction::Unreachable);
        }
        Node::Bin(op, a, b) => {
            expression(body, block, slots, a, false);
            expression(body, block, slots, b, false);
            match crate::ops::wide_bin(op) {
                Some(instruction) => {
                    body.instruction(&instruction);
                    if matches!(op, sake_ssa::ir::Bin::Eq | sake_ssa::ir::Bin::Ult | sake_ssa::ir::Bin::Slt) {
                        body.instruction(&Instruction::I64ExtendI32U);
                    }
                }
                None => {
                    body.instruction(&Instruction::Unreachable);
                }
            }
        }
        Node::Un(op, a) => {
            expression(body, block, slots, a, false);
            body.instruction(&match op {
                Un::Ctz => Instruction::I64Ctz,
                Un::Clz => Instruction::I64Clz,
            });
        }
        Node::Select(c, a, b) => {
            expression(body, block, slots, a, false);
            expression(body, block, slots, b, false);
            expression(body, block, slots, c, false);
            body.instruction(&Instruction::I64Const(0));
            body.instruction(&Instruction::I64Ne);
            body.instruction(&Instruction::Select);
        }
    }
}
