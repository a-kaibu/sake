//! 64 ビットのブロックの受け口の module: ブロックの import `env.load`・`env.store`・`env.compute` を、ホストの Wasm の export に
//! 繋ぐ (32 ビットの [`crate::adapter`] と同じく、言語の境を越えない)。
//!
//! ホストの Wasm は状態の記憶 `env.state` を見られないので、値は受け渡しの領域 ([`SCRATCH`]) とホストの記憶 `env.guest` の中の
//! 受け渡しの領域との間を、受け口が 128 ビットの値二つで写す ([`SCRATCH_BYTES`] バイトの全て。長さによらず同じ命令で済む)。
//!
//! 受け口の import:
//!
//! - `sake.jit_wide_memory(load, addr, len, running) -> i32`: `load` が 0 でなければ `addr` から `len` バイトをホストの受け渡しの領域へ
//!   読み、失敗なら 1、成功なら 0。0 なら領域の `len` バイトを、先頭が `running` のブロックの書き込みとして書き、
//!   [`Stored`](crate::abi::Stored) の番号。約束に合わない呼び出しなら負 (受け口は trap する)。
//! - `sake.jit_wide_compute(code, a, b, c) -> i64`: [`answer`](super::answer)。受け口を通さずそのまま `compute` として export する。
//! - 記憶 `env.state` と `env.guest`: ブロックと同じ二つ。

use wasm_encoder::{BlockType, CodeSection, EntityType, ExportKind, ExportSection, Function, FunctionSection, ImportSection, Instruction, MemArg, Module, TypeSection, ValType};

use super::abi::{NEXT, SCRATCH, SCRATCH_BYTES};
use crate::emit::{at, import_memories};

/// ホストの Wasm から import する関数の名前 (関数の番号の順)。
pub const HOST_IMPORTS: [&str; 2] = ["jit_wide_memory", "jit_wide_compute"];
/// `jit_wide_memory` と `jit_wide_compute` の関数の番号。
const MEMORY: u32 = 0;
const COMPUTE: u32 = 1;
/// 引数: 番地 (i64) と長さ (i32)。
const ADDR: u32 = 0;
const LEN: u32 = 1;
/// 局所変数: 答え (i32)。
const STATUS: u32 = 2;
/// 受け渡しの領域を写すときの一回分。
const LANE: u32 = 16;
const _: () = assert!(SCRATCH_BYTES == 2 * LANE, "受け渡しの領域は 128 ビットの値二つ");

/// 記憶 `env.guest` の `offset` からの 128 ビット。
///
/// # 契約
/// - 後: 記憶 1 の `offset` の、揃えを仮定しない番地
///
/// 篩型で絞らない: 位置はどの値でも (即値へ写すだけ)
#[flux_rs::spec(fn(u32) -> MemArg)]
fn guest(offset: u32) -> MemArg {
    MemArg { target: wasm_encoder::MemArgTarget::Memory(1), ..at(offset, 0) }
}

/// 二つの受け渡しの領域の間を写す命令 (`to_state` ならホストの `host_at` から状態の記憶へ、でなければ逆)。
///
/// # 契約
/// - 後: SCRATCH_BYTES バイトを写す命令を書く
/// - 変える: body
///
/// 篩型で絞らない: 位置はどの値でも (即値へ写すだけ)
#[flux_rs::spec(fn(&mut Function, u32, bool) -> ())]
fn copy(body: &mut Function, host_at: u32, to_state: bool) {
    for lane in [0, LANE] {
        let (state, host) = (at(SCRATCH.saturating_add(lane), 0), guest(host_at.saturating_add(lane)));
        let (from, to) = if to_state { (host, state) } else { (state, host) };
        body.instruction(&Instruction::I32Const(0));
        body.instruction(&Instruction::I32Const(0));
        body.instruction(&Instruction::V128Load(from));
        body.instruction(&Instruction::V128Store(to));
    }
}

/// ブロックの `load` (`load` が真) か `store` の本体。
///
/// # 契約
/// - 後: 書き込みなら値をホストの領域へ写してからホストを呼び、読み出しなら呼んだ後に値を写し、答えを返す。答えが負なら trap する本体
///
/// 篩型で絞らない: 位置はどの値でも (即値へ写すだけ)
#[flux_rs::spec(fn(bool, u32) -> Function)]
fn access(load: bool, host_at: u32) -> Function {
    let mut body = Function::new([(1, ValType::I32)]);
    if !load {
        copy(&mut body, host_at, false);
    }
    body.instruction(&Instruction::I32Const(i32::from(load)));
    body.instruction(&Instruction::LocalGet(ADDR));
    body.instruction(&Instruction::LocalGet(LEN));
    body.instruction(&Instruction::I32Const(0));
    body.instruction(&Instruction::I64Load(at(NEXT, 3)));
    body.instruction(&Instruction::Call(MEMORY));
    body.instruction(&Instruction::LocalTee(STATUS));
    body.instruction(&Instruction::I32Const(0));
    body.instruction(&Instruction::I32LtS);
    body.instruction(&Instruction::If(BlockType::Empty));
    body.instruction(&Instruction::Unreachable);
    body.instruction(&Instruction::End);
    if load {
        copy(&mut body, host_at, true);
    }
    body.instruction(&Instruction::LocalGet(STATUS));
    body.instruction(&Instruction::End);
    body
}

/// 受け口の module。`host_at` はホストの記憶の中の受け渡しの領域の先頭。
///
/// # 契約
/// - 後: ブロックの import と同じ型の `load`・`store`・`compute` を export し、値を `host_at` の領域で受け渡してホストを呼ぶ module @test(the_wide_adapter_carries_values_both_ways) @test(the_wide_adapter_traps_on_a_refused_call)
///
/// 篩型で絞らない: 位置はどの値でも (即値へ写すだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> Vec<u8>)]
pub fn module(host_at: u32) -> Vec<u8> {
    let mut types = TypeSection::new();
    types.ty().function([ValType::I32, ValType::I64, ValType::I32, ValType::I64], [ValType::I32]);
    types.ty().function([ValType::I32, ValType::I64, ValType::I64, ValType::I64], [ValType::I64]);
    types.ty().function([ValType::I64, ValType::I32], [ValType::I32]);
    let mut imports = ImportSection::new();
    import_memories(&mut imports);
    for (name, kind) in HOST_IMPORTS.into_iter().zip([0, 1]) {
        imports.import("sake", name, EntityType::Function(kind));
    }
    let mut functions = FunctionSection::new();
    functions.function(2);
    functions.function(2);
    let mut exports = ExportSection::new();
    exports.export("load", ExportKind::Func, 2);
    exports.export("store", ExportKind::Func, 3);
    exports.export("compute", ExportKind::Func, COMPUTE);
    let mut code = CodeSection::new();
    code.function(&access(true, host_at));
    code.function(&access(false, host_at));
    let mut module = Module::new();
    module.section(&types).section(&imports).section(&functions).section(&exports).section(&code);
    module.finish()
}
