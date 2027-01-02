//! つなぎの関数の本体。

use wasm_encoder::{BlockType, Function, Instruction, ValType};
use crate::abi::{self, Code, LINK_TAGS};
use super::{BLOCKS, CALL_BUDGET, CALL_CODE, CALL_MODULE, CALL_STATE, GUEST_MEMORY, LINKS, MISSING, PC, REMAINING, RUN_TYPE, SLOT, STATE_MEMORY, WARM_MODULE};

/// `call` が欄の無いときに返す: [`MISSING`]。
pub(super) fn missing(body: &mut Function) {
    body.instruction(&Instruction::I32Const(MISSING));
    body.instruction(&Instruction::Return);
}

/// 表 `env.blocks` の欄 (局所変数 `module`) が表の外か空なら [`MISSING`] を返す命令。
#[flux_rs::spec(fn(&mut Function, u32) -> ())]
pub(super) fn refuse_missing(body: &mut Function, module: u32) {
    // 表の外なら呼ばない。
    body.instruction(&Instruction::LocalGet(module));
    body.instruction(&Instruction::TableSize(BLOCKS));
    body.instruction(&Instruction::I32GeU);
    body.instruction(&Instruction::If(BlockType::Empty));
    missing(body);
    body.instruction(&Instruction::End);
    // 欄が空なら呼ばない。
    body.instruction(&Instruction::LocalGet(module));
    body.instruction(&Instruction::TableGet(BLOCKS));
    body.instruction(&Instruction::RefIsNull);
    body.instruction(&Instruction::If(BlockType::Empty));
    missing(body);
    body.instruction(&Instruction::End);
}

/// 状態の記憶の 0 からの欄 `offset` に `value` を書く命令。
#[flux_rs::spec(fn(&mut Function, u32, u32) -> ())]
pub(super) fn store_state_word(body: &mut Function, offset: u32, value: u32) {
    body.instruction(&Instruction::I32Const(0));
    body.instruction(&Instruction::I32Const(value.cast_signed()));
    body.instruction(&Instruction::I32Store(crate::emit::at(offset, 2)));
}

/// 初回呼び出し `warm` の本体。
///
/// # 契約
/// - 後: 欄 `module` が表の外か空なら MISSING を返し、そうでなければ状態の記憶の LAZY_OP を 0 にして、欄の関数を何も実行せずに返る形 (32 ビットなら EFLAGS を TF だけにして `run(1)`、64 ビットなら `run(0)`) で呼び、その形の番号 (Interpret か Short) で返れば 1、他なら 0 を返す本体 @test(the_first_call_runs_the_block_with_only_the_trap_flag) @test(the_first_call_answers_zero_when_the_block_runs_instructions) @test(the_first_call_answers_missing_for_an_empty_or_outside_slot) @test(the_wide_module_calls_with_the_state_of_its_cpu)
pub(super) fn warm_body(key: Key) -> Function {
    let mut body = Function::new([]);
    refuse_missing(&mut body, WARM_MODULE);
    let (lazy, budget, code) = match key {
        Key::Narrow => (abi::LAZY_OP, 1, Code::Interpret),
        Key::Wide => (crate::wide::abi::LAZY_OP, 0, Code::Short),
    };
    store_state_word(&mut body, lazy, 0);
    match key {
        Key::Narrow => store_state_word(&mut body, abi::FLAGS, sake_cpu::Flags::TF),
        Key::Wide => {}
    }
    body.instruction(&Instruction::I64Const(budget));
    body.instruction(&Instruction::LocalGet(WARM_MODULE));
    body.instruction(&Instruction::CallIndirect { type_index: RUN_TYPE, table_index: BLOCKS });
    body.instruction(&Instruction::I32Const(code.number()));
    body.instruction(&Instruction::I32Eq);
    body.instruction(&Instruction::End);
    body
}

/// 状態の記憶の `bytes` バイトを写す命令 (`to_block` ならホストの記憶から状態の記憶へ、でなければ逆)。
#[flux_rs::spec(fn(&mut Function, u32, bool) -> ())]
pub(super) fn copy_state(body: &mut Function, bytes: u32, to_block: bool) {
    if to_block {
        body.instruction(&Instruction::I32Const(0));
        body.instruction(&Instruction::LocalGet(CALL_STATE));
    } else {
        body.instruction(&Instruction::LocalGet(CALL_STATE));
        body.instruction(&Instruction::I32Const(0));
    }
    body.instruction(&Instruction::I32Const(bytes.cast_signed()));
    let (dst_mem, src_mem) = if to_block { (STATE_MEMORY, GUEST_MEMORY) } else { (GUEST_MEMORY, STATE_MEMORY) };
    body.instruction(&Instruction::MemoryCopy { src_mem, dst_mem });
}

/// 呼び口 `call` の本体。
///
/// # 契約
/// - 後: 欄 `module` が表の外か空なら MISSING を返し、そうでなければ状態の記憶をホストの記憶の `state` から写し、欄の関数を `run(budget)` として呼び、状態の記憶を写し戻して返る理由の番号を返す本体。写すのは `bytes` バイト @test(the_caller_copies_the_state_around_the_block_it_calls) @test(the_caller_answers_missing_for_an_empty_or_outside_slot) @test(the_wide_module_calls_with_the_state_of_its_cpu)
pub(super) fn call_body(bytes: u32) -> Function {
    let mut body = Function::new([(1, ValType::I32)]);
    refuse_missing(&mut body, CALL_MODULE);
    copy_state(&mut body, bytes, true);
    body.instruction(&Instruction::LocalGet(CALL_BUDGET));
    body.instruction(&Instruction::LocalGet(CALL_MODULE));
    body.instruction(&Instruction::CallIndirect { type_index: RUN_TYPE, table_index: BLOCKS });
    body.instruction(&Instruction::LocalSet(CALL_CODE));
    copy_state(&mut body, bytes, false);
    body.instruction(&Instruction::LocalGet(CALL_CODE));
    body.instruction(&Instruction::End);
    body
}

/// 番地の幅ごとに違う、欄と印の引き方と、初回呼び出しの仕方。
#[derive(Clone, Copy)]
pub(crate) enum Key {
    /// 32 ビット ([`abi::link_slot`]、印は 4 バイトずつ)。
    Narrow,
    /// 64 ビット ([`abi::Linked::slot`]、印は 8 バイトずつ)。
    Wide,
}

/// 番地 PC の欄の番号を積む。
///
/// # 契約
/// - 後: 番地の型の [`abi::Linked::slot`] と同じ式の値を i32 で積む命令を書く @test(chained_calls_returns_and_jumps_match_at_every_budget) @test(x64_runs_match_the_reference_at_every_budget)
pub(super) fn slot_of(body: &mut Function, key: Key) {
    body.instruction(&Instruction::LocalGet(PC));
    match key {
        Key::Narrow => {
            body.instruction(&Instruction::I32Const(abi::LINK_HASH.cast_signed()));
            body.instruction(&Instruction::I32Mul);
            body.instruction(&Instruction::I32Const(abi::LINK_SHIFT.cast_signed()));
            body.instruction(&Instruction::I32ShrU);
        }
        Key::Wide => {
            body.instruction(&Instruction::I64Const(abi::WIDE_LINK_HASH.cast_signed()));
            body.instruction(&Instruction::I64Mul);
            body.instruction(&Instruction::I64Const(i64::from(abi::WIDE_LINK_SHIFT)));
            body.instruction(&Instruction::I64ShrU);
            body.instruction(&Instruction::I32WrapI64);
        }
    }
}

/// 積んだ欄の番号の印 (状態の記憶の LINK_TAGS から) が番地 PC と違うか。
///
/// # 契約
/// - 後: 積んだ欄の番号を消費し、その欄の印が PC と違えば 1、同じなら 0 を積む命令を書く @test(two_blocks_on_one_slot_both_stay_linked)
pub(super) fn tag_differs(body: &mut Function, key: Key) {
    let (log, load, differs) = match key {
        Key::Narrow => (2, Instruction::I32Load(crate::emit::at(LINK_TAGS, 2)), Instruction::I32Ne),
        Key::Wide => (3, Instruction::I64Load(crate::emit::at(LINK_TAGS, 3)), Instruction::I64Ne),
    };
    body.instruction(&Instruction::I32Const(log));
    body.instruction(&Instruction::I32Shl);
    body.instruction(&load);
    body.instruction(&Instruction::LocalGet(PC));
    body.instruction(&differs);
}

/// つながらないときに返す: Next。
pub(super) fn give_up(body: &mut Function) {
    body.instruction(&Instruction::I32Const(Code::Next.number()));
    body.instruction(&Instruction::Return);
}

/// ブロックを置いていないつなぎの表の欄の関数 ([`super::MISS_EXPORT`]) の本体。
///
/// # 契約
/// - 後: 何もせずに Next を返す本体 @test(every_link_slot_answers_next_before_a_block_is_placed)
pub(super) fn miss_body() -> Function {
    let mut body = Function::new([]);
    body.instruction(&Instruction::I32Const(Code::Next.number()));
    body.instruction(&Instruction::End);
    body
}

/// module の始まりの関数: つなぎの表の全ての欄に関数 `miss` を置く本体。
///
/// # 契約
/// - 後: つなぎの表の LINK_SLOTS 欄の全てを関数 `miss` にする本体 @test(every_link_slot_answers_next_before_a_block_is_placed)
#[flux_rs::spec(fn(u32) -> Function)]
pub(super) fn fill_body(miss: u32) -> Function {
    let mut body = Function::new([]);
    body.instruction(&Instruction::I32Const(0));
    body.instruction(&Instruction::RefFunc(miss));
    body.instruction(&Instruction::I32Const(abi::LINK_SLOTS.cast_signed()));
    body.instruction(&Instruction::TableFill(LINKS));
    body.instruction(&Instruction::End);
    body
}

/// ブロックの module の中の `chain(残りの実行量, 次の番地)` の本体。`run` はブロックの `run` の型の番号、表 0 がつなぎの表。
///
/// # 契約
/// - 前: つなぎの表のどの欄も空でない (ブロックを置いていない欄は [`miss_body`] の関数) @caller
/// - 後: 実行量が残り、PC の欄 (Linked::slot と同じ式) かその相方の欄 (link_partner と同じ式) の印が PC なら、その欄の関数へ末尾呼び出しで移り、そうでなければ Next を返す本体 @test(chained_calls_returns_and_jumps_match_at_every_budget) @test(x64_runs_match_the_reference_at_every_budget)
pub(super) fn chain_body(key: Key, run: u32) -> Function {
    let mut body = Function::new([(1, ValType::I32)]);
    // 実行量が尽きていれば移らない。
    body.instruction(&Instruction::LocalGet(REMAINING));
    body.instruction(&Instruction::I64Eqz);
    body.instruction(&Instruction::If(BlockType::Empty));
    give_up(&mut body);
    body.instruction(&Instruction::End);
    // 欄の番号 (abi::Linked::slot と同じ式) と、欄の印。
    slot_of(&mut body, key);
    body.instruction(&Instruction::LocalTee(SLOT));
    tag_differs(&mut body, key);
    // PC の欄の印が違えば、組の相方の欄 (abi::link_partner と同じ式) の印を見る。
    body.instruction(&Instruction::If(BlockType::Empty));
    body.instruction(&Instruction::LocalGet(SLOT));
    body.instruction(&Instruction::I32Const(1));
    body.instruction(&Instruction::I32Xor);
    body.instruction(&Instruction::LocalTee(SLOT));
    tag_differs(&mut body, key);
    body.instruction(&Instruction::If(BlockType::Empty));
    give_up(&mut body);
    body.instruction(&Instruction::End);
    body.instruction(&Instruction::End);
    // 欄は空にならない (ブロックを置いていない欄は MISS_EXPORT の関数) ので、確かめずに移る。
    body.instruction(&Instruction::LocalGet(REMAINING));
    body.instruction(&Instruction::LocalGet(SLOT));
    body.instruction(&Instruction::ReturnCallIndirect { type_index: run, table_index: LINKS });
    body.instruction(&Instruction::End);
    body
}
