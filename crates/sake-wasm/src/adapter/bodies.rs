//! 読み書きと演算の関数の本体。

use sake_num::{Absent, OrAbsent as _};
use wasm_encoder::{BlockType, Function, Instruction, MemArg, ValType};
use crate::abi::{Import, RUNNING, SCRATCH, SCRATCH_BYTES};
use super::{HIGH, LOAD, MEMORY, STORE, arith_function, fields, words};

/// 受け渡しの領域の先頭への、揃え `align` の記憶の番地。
pub(super) fn scratch(align: u32) -> MemArg {
    crate::emit::at(SCRATCH, align)
}

/// スタックの上の値が負なら trap する (値は残す)。`local` は同じ型の局所変数。
#[flux_rs::spec(fn(&mut Function, u32, bool) -> ())]
pub(super) fn trap_if_negative(body: &mut Function, local: u32, wide: bool) {
    body.instruction(&Instruction::LocalTee(local));
    if wide {
        body.instruction(&Instruction::I64Const(0));
        body.instruction(&Instruction::I64LtS);
    } else {
        body.instruction(&Instruction::I32Const(0));
        body.instruction(&Instruction::I32LtS);
    }
    body.instruction(&Instruction::If(BlockType::Empty));
    body.instruction(&Instruction::Unreachable);
    body.instruction(&Instruction::End);
    body.instruction(&Instruction::LocalGet(local));
}

/// 引数 1 (`len`) が `len` と等しいか。
#[flux_rs::spec(fn(&mut Function, i32) -> ())]
pub(super) fn len_is(body: &mut Function, len: i32) {
    body.instruction(&Instruction::LocalGet(1));
    body.instruction(&Instruction::I32Const(len));
    body.instruction(&Instruction::I32Eq);
}

/// `len` が 1・2・4 か。
pub(super) fn word_sized(body: &mut Function) {
    len_is(body, 1);
    len_is(body, 2);
    body.instruction(&Instruction::I32Or);
    len_is(body, 4);
    body.instruction(&Instruction::I32Or);
}

/// `len` が 1・2・4 なら入る `if` を開き、`addr`・`len` を積む ([`otherwise_block`] が閉じる)。
pub(super) fn word_path(body: &mut Function) {
    word_sized(body);
    body.instruction(&Instruction::If(BlockType::Result(ValType::I32)));
    body.instruction(&Instruction::LocalGet(0));
    body.instruction(&Instruction::LocalGet(1));
}

/// 受け渡しの領域のうち、命令が扱うバイトだけを写す。0 は状態の記憶、1 はホストの記憶。
fn copy(body: &mut Function, host_at: u32, load: bool) {
    let (to, from, dst_mem, src_mem) = if load { (SCRATCH, host_at, 0, 1) } else { (host_at, SCRATCH, 1, 0) };
    body.instruction(&Instruction::I32Const(to.cast_signed()));
    body.instruction(&Instruction::I32Const(from.cast_signed()));
    body.instruction(&Instruction::LocalGet(1));
    body.instruction(&Instruction::MemoryCopy { src_mem, dst_mem });
}

/// 1・2・4 バイト以外もホストの Wasm を直に呼ぶ。書く前に長さを調べ、読み出しが成功したときだけ状態に写す。
fn otherwise_block(body: &mut Function, host_at: u32, local: u32, load: bool) {
    body.instruction(&Instruction::Else);
    body.instruction(&Instruction::LocalGet(1));
    body.instruction(&Instruction::I32Const(SCRATCH_BYTES.cast_signed()));
    body.instruction(&Instruction::I32GtU);
    body.instruction(&Instruction::If(BlockType::Empty));
    body.instruction(&Instruction::Unreachable);
    body.instruction(&Instruction::End);
    if !load {
        copy(body, host_at, false);
    }
    body.instruction(&Instruction::I32Const(i32::from(load)));
    body.instruction(&Instruction::LocalGet(0));
    body.instruction(&Instruction::LocalGet(1));
    body.instruction(&Instruction::I32Const(0));
    body.instruction(&Instruction::I32Load(crate::emit::at(RUNNING, 2)));
    body.instruction(&Instruction::Call(MEMORY));
    if load {
        body.instruction(&Instruction::LocalTee(local));
        body.instruction(&Instruction::I32Eqz);
        body.instruction(&Instruction::If(BlockType::Empty));
        copy(body, host_at, true);
        body.instruction(&Instruction::End);
        body.instruction(&Instruction::LocalGet(local));
    }
    body.instruction(&Instruction::End);
    trap_if_negative(body, local, false);
}

/// `load(addr, len) -> status`。局所変数 2 は jit_load の答え (i64)。
///
/// # 契約
/// - 後: `load(addr, len) -> status` の本体: 1・2・4 バイトは jit_load の答えを受け渡しの領域へ置き、他の長さは jit_memory で読み成功時だけ写す。約束に合わない答えは trap @test(memory_matches_ram)
pub(super) fn load(body: &mut Function, host_at: u32) {
    word_path(body);
    body.instruction(&Instruction::Call(LOAD));
    trap_if_negative(body, 2, true);
    body.instruction(&Instruction::I64Const(32));
    body.instruction(&Instruction::I64ShrU);
    body.instruction(&Instruction::I32WrapI64);
    body.instruction(&Instruction::If(BlockType::Result(ValType::I32)));
    body.instruction(&Instruction::I32Const(1));
    body.instruction(&Instruction::Else);
    for (len, store) in [(1, Instruction::I32Store8(scratch(0))), (2, Instruction::I32Store16(scratch(1)))] {
        len_is(body, len);
        body.instruction(&Instruction::If(BlockType::Empty));
        body.instruction(&Instruction::I32Const(0));
        body.instruction(&Instruction::LocalGet(2));
        body.instruction(&Instruction::I32WrapI64);
        body.instruction(&store);
        body.instruction(&Instruction::Else);
    }
    body.instruction(&Instruction::I32Const(0));
    body.instruction(&Instruction::LocalGet(2));
    body.instruction(&Instruction::I32WrapI64);
    body.instruction(&Instruction::I32Store(scratch(2)));
    body.instruction(&Instruction::End);
    body.instruction(&Instruction::End);
    body.instruction(&Instruction::I32Const(0));
    body.instruction(&Instruction::End);
    otherwise_block(body, host_at, 3, true);
}

/// `store(addr, len) -> status`。局所変数 2 は jit_store の答え (i32)。
///
/// # 契約
/// - 後: `store(addr, len) -> status` の本体: 1・2・4 バイトは受け渡しの領域の値と RUNNING で jit_store を呼び、他の長さは jit_memory で書く。約束に合わない答えは trap @test(memory_matches_ram)
pub(super) fn store(body: &mut Function, host_at: u32) {
    word_path(body);
    for (len, load) in [(1, Instruction::I32Load8U(scratch(0))), (2, Instruction::I32Load16U(scratch(1)))] {
        len_is(body, len);
        body.instruction(&Instruction::If(BlockType::Result(ValType::I32)));
        body.instruction(&Instruction::I32Const(0));
        body.instruction(&load);
        body.instruction(&Instruction::Else);
    }
    body.instruction(&Instruction::I32Const(0));
    body.instruction(&Instruction::I32Load(scratch(2)));
    body.instruction(&Instruction::End);
    body.instruction(&Instruction::End);
    body.instruction(&Instruction::I32Const(0));
    body.instruction(&Instruction::I32Load(crate::emit::at(RUNNING, 2)));
    body.instruction(&Instruction::Call(STORE));
    otherwise_block(body, host_at, 2, false);
}

/// 演算の import: 演算の口を引数のまま呼び、二語の演算なら二語目も受ける。引数の後の局所変数は
/// 語 (i64) が二つ。
///
/// # 契約
/// - 前: `import` は演算の import @caller
/// - 後: 演算の口を引数のまま呼び、二語の演算なら jit_high も受け、負なら trap し、置き場ごとに結果を取り出して積む命令を書く @test(arith_matches_helpers)
pub(super) fn arith(body: &mut Function, import: Import) {
    let (params, _) = import.arity();
    let params = u32::from(params);
    for at in 0..params {
        body.instruction(&Instruction::LocalGet(at));
    }
    // 演算の口の無い import はここへ来ない (module が演算の import にだけ使う)。
    body.instruction(&arith_function(import).map(Instruction::Call).absent(Absent::NotFound, Instruction::Unreachable));
    trap_if_negative(body, params, true);
    body.instruction(&Instruction::Drop);
    if words(import) > 1 {
        body.instruction(&Instruction::Call(HIGH));
        trap_if_negative(body, params.saturating_add(1), true);
        body.instruction(&Instruction::Drop);
    }
    for field in fields(import) {
        body.instruction(&Instruction::LocalGet(params.saturating_add(field.word)));
        body.instruction(&Instruction::I64Const(i64::from(field.shift)));
        body.instruction(&Instruction::I64ShrU);
        body.instruction(&Instruction::I32WrapI64);
        if field.bits < 32 {
            let mask = 1u32.unbounded_shl(field.bits).wrapping_sub(1);
            body.instruction(&Instruction::I32Const(mask.cast_signed()));
            body.instruction(&Instruction::I32And);
        }
    }
}
