//! つなぎの module: ブロックが Next で抜けるときに末尾呼び出しする `chain(remaining, eip) -> code`
//! を一つだけ持つ module。
//!
//! つなぎの表 `env.links` (funcref の表、[`LINK_SLOTS`] 欄) を import するのはこの module だけで、
//! ブロックは表を import せずに `env.chain` を末尾呼び出しする (`return_call`)。V8 は表を import する
//! Instance ごとに表の大きさの分の仕事をし、表を import した Instance の数だけ `Table.set` が重くなる
//! (docs/measurements.md「つなぎの表を一つの module に持たせる」)。表を一つの Instance に閉じれば、
//! ブロックの Instance は表の大きさにも、それまでに作った Instance の数にも依らない。
//!
//! `chain` は、残りの実行量 `remaining` が 0 でなく、`eip` の欄 ([`abi::link_slot`]) かその組の相方の欄
//! ([`abi::link_partner`]) の印 (状態の記憶の [`LINK_TAGS`] から) が `eip` で、その欄に関数があれば、`remaining` でその関数へ末尾呼び出し
//! (`return_call_indirect`) で移る。どれかが欠ければ [`Code::Next`] を返す (ブロックは Next で抜けた
//! ときだけ `chain` を呼ぶので、つながらなければそのまま Next で返る)。
//!
//! もう一つの export `flags(op, a, b, prior) -> eflags` は、状態に置いた遅延したフラグ ([`abi::LAZY_OP`]) から
//! EFLAGS を作る。式は sake-ssa の [`sake_ssa::lazy::materialize`] (持ち上げと同じ式) をそのまま Wasm にした
//! もので、EFLAGS を読むブロックが入口で呼ぶ。
//!
//! 三つ目の export `call(module, state, budget) -> code` は呼び口: ホストの Wasm (sake_node.wasm) がブロックを、
//! 言語の境 (JavaScript) を越えずに呼ぶ ([`CALL_EXPORT`])。ホストの Wasm はブロックの `run` を直に呼べない
//! (ブロックは別の Instance で、呼び先は実行の途中で増える)。JavaScript で受けて呼ぶと、ブロックに入るたびに
//! Wasm → JavaScript → Wasm と境を越え、実行量 (i64) は BigInt に、状態の記憶は JavaScript の配列の写しになる。
//! `call` は、ブロックの `run` を置いた表 `env.blocks` の欄 `module` が表の外か空なら [`MISSING`] を返し (何も写さない)、
//! そうでなければホストの記憶 `env.guest` の `state` から [`abi::STATE_BYTES`] バイトを状態の記憶の 0 へ写し、欄の関数を
//! `run(budget)` として呼び、状態の記憶を `state` へ写し戻して返る理由の番号を返す。
//!
//! 四つ目の export `warm(module) -> 1 か 0` は初回呼び出し ([`WARM_EXPORT`]): V8 は関数を初めて呼ぶときにコンパイルする
//! (遅延コンパイル、`WebAssembly.Module`・`Instance` の時間には出ない)。ホストは読み込んだブロックを表に置いた直後に
//! `warm` を呼び、その費用を読み込みに数える (最初の実行やつなぎの呼び出しの中に紛れさせない)。`warm` は状態の記憶の
//! EFLAGS を TF だけにし遅延したフラグを消して ([`abi::LAZY_OP`] を 0)、欄の関数を `run(1)` として呼ぶ。ブロックは入口で
//! TF を見て何もせずに Interpret で返る (emit.rs と tier.rs の入口)。Interpret で返れば 1、他の理由なら 0 (ブロックが
//! 命令を実行した)、欄が表の外か空なら [`MISSING`]。状態の記憶は呼び口 `call` が呼ぶたびにホストの記憶から写し直すので、
//! 書き戻さない。
//!
//! import: 記憶 `env.state` (記憶 0、ブロックと同じ状態の記憶)、記憶 `env.guest` (記憶 1、ホストの記憶)、
//! 表 `env.links` (表 0) と表 `env.blocks` (表 1、ホストが欄を足すたびに伸ばす)。export: `chain`・`flags`・`call`・`warm`。
//! 表を import するのはこの module だけ (lint link-table-owner)。
//!
//! 64 ビットの番地のブロック ([`crate::wide`]) のつなぎの module ([`wide_module`]) は `chain(remaining: i64, pc: i64) -> code`・
//! `call`・`warm` を export する。欄と印の引き方は同じ形で、番地の幅と式の定数だけが違う ([`Key`])。`call` が写すのは、その CPU の
//! 状態の記憶の長さ。64 ビットのブロックは TF を見ないので、`warm` は実行量 0 で呼び、ブロックは入口で何もせずに Short で返る。

use wasm_encoder::{
    BlockType, CodeSection, EntityType, ExportKind, ExportSection, Function, FunctionSection, ImportSection, Instruction,
    Module, RefType, TableType, TypeSection, ValType,
};

use crate::abi::{self, Code, LINK_SLOTS, LINK_TAGS};

pub use crate::flags::{FLAGS_MAX_VALUES, Formula, formula, function as flags_function};

/// `flags` の関数の本体 (局所変数の宣言と命令)。式を組み立てるのは、どのエンジンでも同じ仕事なので、ビルドの
/// ときに build.rs が [`crate::flags::function`] で作る (エンジンを作るたびの約 93 万命令が無くなる)。
pub const FLAGS_BODY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/flags.wasm"));

/// export する関数の名前 (ブロックは `env.chain` として import する)。
pub const EXPORT: &str = "chain";
/// 遅延したフラグを作る関数の export の名前 (ブロックは `env.flags` として import する)。
pub const FLAGS_EXPORT: &str = "flags";
/// `flags` の型 (演算の番号, a, b, 前の EFLAGS) -> EFLAGS。
pub const FLAGS_PARAMS: [ValType; 4] = [ValType::I32; 4];
/// `flags` の結果の型。
pub const FLAGS_RESULTS: [ValType; 1] = [ValType::I32];
/// `flags` の型の番号 (この module の中)。
const FLAGS_TYPE: u32 = 4;

/// 呼び口の export の名前。
pub const CALL_EXPORT: &str = "call";
/// `call` の型 (ブロックの番号, ホストの記憶の中の状態の記憶の位置, 実行量) -> 返る理由の番号 (欄が無ければ [`MISSING`])。
pub const CALL_PARAMS: [ValType; 3] = [ValType::I32, ValType::I32, ValType::I64];
/// `call` の結果の型。
pub const CALL_RESULTS: [ValType; 1] = [ValType::I32];
/// `call` が、欄が表の外か空のときに返す番号。
pub const MISSING: i32 = -1;
/// `call` の型の番号 (この module の中)。
const CALL_TYPE: u32 = 2;
/// `call` の引数: ブロックの番号 (i32)。
const CALL_MODULE: u32 = 0;
/// `call` の引数: ホストの記憶の中の状態の記憶の位置 (i32)。
const CALL_STATE: u32 = 1;
/// `call` の引数: 実行量 (i64)。
const CALL_BUDGET: u32 = 2;
/// `call` の局所変数: 返る理由の番号 (i32)。
const CALL_CODE: u32 = 3;
/// 初回呼び出しの export の名前。
pub const WARM_EXPORT: &str = "warm";
/// `warm` の型 (ブロックの番号) -> Interpret で返れば 1、他なら 0 (欄が無ければ [`MISSING`])。
pub const WARM_PARAMS: [ValType; 1] = [ValType::I32];
/// `warm` の結果の型。
pub const WARM_RESULTS: [ValType; 1] = [ValType::I32];
/// `warm` の型の番号 (この module の中)。
const WARM_TYPE: u32 = 3;
/// `warm` の引数: ブロックの番号 (i32)。
const WARM_MODULE: u32 = 0;
/// 状態の記憶 (記憶の番号)。
const STATE_MEMORY: u32 = 0;
/// ホストの記憶 (記憶の番号)。
const GUEST_MEMORY: u32 = 1;
/// つなぎの表 (表の番号)。
const LINKS: u32 = 0;
/// ブロックの `run` を置く表 (表の番号)。
const BLOCKS: u32 = 1;

/// `chain` の型の番号 (この module の中)。
const CHAIN_TYPE: u32 = 0;
/// ブロックの `run` の型の番号 (この module の中、`return_call_indirect` が使う)。
const RUN_TYPE: u32 = 1;
/// 引数: 残りの実行量 (i64)。
const REMAINING: u32 = 0;
/// 引数: 次の番地 (32 ビットなら i32、64 ビットなら i64)。
const PC: u32 = 1;
/// 局所変数: 欄の番号 (i32)。
const SLOT: u32 = 2;

/// ブロックが import する `chain` の型 (残りの実行量, 次の EIP) -> 返る理由。
pub const PARAMS: [ValType; 2] = [ValType::I64, ValType::I32];
/// `chain` の結果の型。
pub const RESULTS: [ValType; 1] = [ValType::I32];

/// つなぎの表の型 (実行器が作る表と、この module の import が同じ型であること)。
///
/// # 契約
/// - 後: つなぎの表の型 (funcref、LINK_SLOTS 欄で大きさは固定) @test(only_the_chain_module_imports_the_link_table)
#[must_use]
pub fn table_type() -> TableType {
    let slots = u64::from(LINK_SLOTS);
    TableType { element_type: RefType::FUNCREF, table64: false, minimum: slots, maximum: Some(slots), shared: false }
}

/// ブロックの `run` を置く表の型 (ホストが作る表と、この module の import が同じ型であること)。
///
/// # 契約
/// - 後: funcref の表 (初めの大きさ 0、上限なし。ホストが欄を足すたびに伸ばす) @test(the_caller_copies_the_state_around_the_block_it_calls)
#[must_use]
pub const fn blocks_table_type() -> TableType {
    TableType { element_type: RefType::FUNCREF, table64: false, minimum: 0, maximum: None, shared: false }
}

/// `call` が欄の無いときに返す: [`MISSING`]。
///
/// # 契約
/// - 後: MISSING を返す命令を書く
/// - 変える: body
fn missing(body: &mut Function) {
    body.instruction(&Instruction::I32Const(MISSING));
    body.instruction(&Instruction::Return);
}

/// 表 `env.blocks` の欄 (局所変数 `module`) が表の外か空なら [`MISSING`] を返す命令。
///
/// # 契約
/// - 後: 欄が表の外か空なら MISSING を返し、そうでなければ何もしない命令を書く
/// - 変える: body
///
/// 篩型で絞らない: 局所変数の番号はどの値でも (命令に書くだけ)
#[flux_rs::spec(fn(&mut Function, u32) -> ())]
fn refuse_missing(body: &mut Function, module: u32) {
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
///
/// # 契約
/// - 後: 状態の記憶の `offset` の語を `value` にする命令を書く
/// - 変える: body
///
/// 篩型で絞らない: 欄と語はどの値でも (命令に書くだけ)
#[flux_rs::spec(fn(&mut Function, u32, u32) -> ())]
fn store_state_word(body: &mut Function, offset: u32, value: u32) {
    body.instruction(&Instruction::I32Const(0));
    body.instruction(&Instruction::I32Const(value.cast_signed()));
    body.instruction(&Instruction::I32Store(crate::emit::at(offset, 2)));
}

/// 初回呼び出し `warm` の本体。
///
/// # 契約
/// - 後: 欄 `module` が表の外か空なら MISSING を返し、そうでなければ状態の記憶の LAZY_OP を 0 にして、欄の関数を何も実行せずに返る形 (32 ビットなら EFLAGS を TF だけにして `run(1)`、64 ビットなら `run(0)`) で呼び、その形の番号 (Interpret か Short) で返れば 1、他なら 0 を返す本体 @test(the_first_call_runs_the_block_with_only_the_trap_flag) @test(the_first_call_answers_zero_when_the_block_runs_instructions) @test(the_first_call_answers_missing_for_an_empty_or_outside_slot) @test(the_wide_module_calls_with_the_state_of_its_cpu)
fn warm_body(key: Key) -> Function {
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
///
/// # 契約
/// - 後: ホストの記憶の `state` と状態の記憶の 0 の間で `bytes` バイトを写す命令を書く
/// - 変える: body
///
/// 篩型で絞らない: 長さはどの値でも (命令に書くだけ)
#[flux_rs::spec(fn(&mut Function, u32, bool) -> ())]
fn copy_state(body: &mut Function, bytes: u32, to_block: bool) {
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
///
/// 篩型で絞らない: 長さはどの値でも (命令に書くだけ)
#[flux_rs::spec(fn(u32) -> Function)]
fn call_body(bytes: u32) -> Function {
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

/// 64 ビットの番地のブロックが import する `chain` の型 (残りの実行量, 次の番地) -> 返る理由 ([`RESULTS`])。
pub const WIDE_PARAMS: [ValType; 2] = [ValType::I64; 2];

/// 番地の幅ごとに違う、欄と印の引き方と、初回呼び出しの仕方。
#[derive(Clone, Copy)]
enum Key {
    /// 32 ビット ([`abi::link_slot`]、印は 4 バイトずつ)。
    Narrow,
    /// 64 ビット ([`abi::Linked::slot`]、印は 8 バイトずつ)。
    Wide,
}

/// 番地 PC の欄の番号を積む。
///
/// # 契約
/// - 後: 番地の型の [`abi::Linked::slot`] と同じ式の値を i32 で積む命令を書く @test(chained_calls_returns_and_jumps_match_at_every_budget) @test(x64_runs_match_the_reference_at_every_budget)
/// - 変える: body
fn slot_of(body: &mut Function, key: Key) {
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
/// - 変える: body
fn tag_differs(body: &mut Function, key: Key) {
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
///
/// # 契約
/// - 後: Next の番号を返す命令を書く
/// - 変える: body
fn give_up(body: &mut Function) {
    body.instruction(&Instruction::I32Const(Code::Next.number()));
    body.instruction(&Instruction::Return);
}

/// `chain` の本体。
///
/// # 契約
/// - 後: 実行量が残り、PC の欄 (Linked::slot と同じ式) かその相方の欄 (link_partner と同じ式) の印が PC で、その欄に関数があれば、その関数へ末尾呼び出しで移り、そうでなければ Next を返す本体 @test(chained_calls_returns_and_jumps_match_at_every_budget) @test(x64_runs_match_the_reference_at_every_budget)
fn chain_body(key: Key) -> Function {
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
    // 欄が空なら移らない。
    body.instruction(&Instruction::LocalGet(SLOT));
    body.instruction(&Instruction::TableGet(LINKS));
    body.instruction(&Instruction::RefIsNull);
    body.instruction(&Instruction::If(BlockType::Empty));
    give_up(&mut body);
    body.instruction(&Instruction::End);
    body.instruction(&Instruction::LocalGet(REMAINING));
    body.instruction(&Instruction::LocalGet(SLOT));
    body.instruction(&Instruction::ReturnCallIndirect { type_index: RUN_TYPE, table_index: LINKS });
    body.instruction(&Instruction::End);
    body
}

/// 64 ビットの CPU `I` のブロックのつなぎの module。
///
/// # 契約
/// - 拒む: 状態の記憶の長さが 32 ビットに収まらなければ `None`
/// - 後: つなぎの表 `env.links` とブロックの表 `env.blocks` を import し、`chain(残りの実行量, 次の番地)` と、`I` の状態の記憶を写す `call` と、実行量 0 で呼ぶ `warm` を export する module @test(x64_runs_match_the_reference_at_every_budget) @test(the_wide_module_calls_with_the_state_of_its_cpu)
#[must_use]
///
/// 篩型で絞らない: 整数を受け取らず返さない (module のバイト列を作るだけ)
#[flux_rs::spec(fn<I>() -> Option<Vec<u8>>)]
pub fn wide_module<I: crate::wide::dispatch::Arch>() -> Option<Vec<u8>> {
    Some(assemble(Key::Wide, u32::try_from(I::BLANK.as_ref().len()).ok()?))
}

/// つなぎの module。
///
/// # 契約
/// - 後: つなぎの module: `chain(残りの実行量, 次の EIP)` は、実行量が残り、EIP の欄 (link_slot と同じ式) かその相方の欄 (link_partner と同じ式) の印が同じ EIP で、その欄に関数があれば、その関数へ末尾呼び出しで移り、そうでなければ Next を返す。`flags` は遅延したフラグから EFLAGS を作り、`call` は表 `env.blocks` のブロックを状態の記憶を写して呼び、`warm` は TF だけを立ててブロックを一度呼ぶ (初回呼び出し)。表を import するのはこの module だけ @test(only_the_chain_module_imports_the_link_table) @test(the_first_call_runs_the_block_with_only_the_trap_flag) @test(chained_calls_returns_and_jumps_match_at_every_budget) @test(the_caller_copies_the_state_around_the_block_it_calls)
#[must_use]
///
/// 篩型で絞らない: 整数を受け取らず返さない (module のバイト列を作るだけ)
#[flux_rs::spec(fn() -> Vec<u8>)]
pub fn module() -> Vec<u8> {
    assemble(Key::Narrow, abi::STATE_BYTES)
}

/// `call` が状態の記憶の `state_bytes` バイトを写す、つなぎの module。
///
/// # 契約
/// - 後: 番地の幅が `key` の、`chain`・`call`・`warm` (32 ビットなら `flags` も) を export する module
///
/// 篩型で絞らない: 長さはどの値でも (命令に書くだけ)
#[flux_rs::spec(fn(Key, u32) -> Vec<u8>)]
fn assemble(key: Key, state_bytes: u32) -> Vec<u8> {
    let mut types = TypeSection::new();
    match key {
        Key::Narrow => types.ty().function(PARAMS, RESULTS),
        Key::Wide => types.ty().function(WIDE_PARAMS, RESULTS),
    }
    types.ty().function([ValType::I64], [ValType::I32]);
    types.ty().function(CALL_PARAMS, CALL_RESULTS);
    types.ty().function(WARM_PARAMS, WARM_RESULTS);
    types.ty().function(FLAGS_PARAMS, FLAGS_RESULTS);
    let mut imports = ImportSection::new();
    crate::emit::import_memories(&mut imports);
    imports.import("env", "links", EntityType::Table(table_type()));
    imports.import("env", "blocks", EntityType::Table(blocks_table_type()));
    let mut functions = FunctionSection::new();
    functions.function(CHAIN_TYPE);
    functions.function(CALL_TYPE);
    functions.function(WARM_TYPE);
    let mut exports = ExportSection::new();
    exports.export(EXPORT, ExportKind::Func, 0);
    exports.export(CALL_EXPORT, ExportKind::Func, 1);
    exports.export(WARM_EXPORT, ExportKind::Func, 2);
    let mut code = CodeSection::new();
    code.function(&chain_body(key));
    code.function(&call_body(state_bytes));
    code.function(&warm_body(key));
    match key {
        Key::Narrow => {
            functions.function(FLAGS_TYPE);
            exports.export(FLAGS_EXPORT, ExportKind::Func, 3);
            code.raw(FLAGS_BODY);
        }
        Key::Wide => {}
    }
    let mut module = Module::new();
    module.section(&types).section(&imports).section(&functions).section(&exports).section(&code);
    module.finish()
}

/// 状態の記憶の EFLAGS が遅延していれば ([`abi::LAZY_OP`] が 0 でない)、`env.flags` (関数 `function`) で作って
/// 局所変数 `flags` に置き、記憶も作った EFLAGS にして遅延を消す。baseline のブロックは EFLAGS を値として
/// 読み書きするので、入口で必ず作る。
///
/// # 契約
/// - 前: 局所変数 `flags` は記憶の EFLAGS の欄の値 @caller
/// - 後: 遅延していれば、局所変数 `flags` と記憶の EFLAGS の欄を作った EFLAGS にし、LAZY_OP を 0 にする命令を足す @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: body.bytes, body.depth
///
/// 篩型で絞らない: 局所変数と関数の番号の確かさは呼ぶ側の責任 (前の契約は caller)
#[flux_rs::spec(fn(&mut crate::body::Body, u32, u32) -> ())]
pub(crate) fn materialize(body: &mut crate::body::Body, flags: u32, function: u32) {
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I32Load(crate::emit::at(abi::LAZY_OP, 2)));
    body.push(Instruction::If(BlockType::Empty));
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I32Load(crate::emit::at(abi::LAZY_OP, 2)));
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I32Load(crate::emit::at(abi::LAZY_A, 2)));
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I32Load(crate::emit::at(abi::LAZY_B, 2)));
    body.push(Instruction::LocalGet(flags));
    body.push(Instruction::Call(function));
    body.push(Instruction::LocalSet(flags));
    body.push(Instruction::I32Const(0));
    body.push(Instruction::LocalGet(flags));
    body.push(Instruction::I32Store(crate::emit::at(abi::FLAGS, 2)));
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I32Store(crate::emit::at(abi::LAZY_OP, 2)));
    body.push(Instruction::End);
}
