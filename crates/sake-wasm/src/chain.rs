//! ブロックのつなぎ。
//!
//! つなぎの表 `env.links` (funcref の表、[`LINK_SLOTS`] 欄) はつなぎの module とブロックの module の両方が import する。ブロックは Next で抜けるときに、自分の module の中の関数 `chain(remaining, eip) -> code`
//! ([`chain_entry`]) を末尾呼び出しし、`chain` が表を引いて次のブロックへ移る。`chain` をブロックの module に置くのは、
//! 別の module の関数を経ると、移るたびに別の Instance への呼び出しが一つ増えるから (docs/measurements.md
//! 「ブロックがつなぎの表を直に引く」)。
//!
//! 表を import する Instance の費用: V8 13.6 (Node 24、Chrome 136) より前は、Instance の作成と `Table.set` が、同じ表を
//! import した Instance の数に比例して重くなる (Node 22 は 5,000 個で 1 つ 3 ms)。sake が前提にする版では表を分け合うので
//! 増えない。
//!
//! `chain` は、残りの実行量 `remaining` が 0 でなく、`eip` の欄 ([`abi::link_slot`]) かその組の相方の欄
//! ([`abi::link_partner`]) の印 (状態の記憶の [`LINK_TAGS`] から) が `eip` なら、`remaining` でその欄の関数へ末尾呼び出し
//! (`return_call_indirect`) で移る。どれかが欠ければ [`Code::Next`] を返す。表の欄は空にしない (ブロックを置いていない欄は
//! [`MISS_EXPORT`] の Next を返すだけの関数) ので、欄を外した後に印が残っていても Next で返る。
//!
//! つなぎの module の export `flags(op, a, b, prior) -> eflags` は、状態に置いた遅延したフラグ ([`abi::LAZY_OP`]) から
//! EFLAGS を作る。式は sake-ssa の [`sake_ssa::lazy::materialize`] (持ち上げと同じ式) をそのまま Wasm にした
//! もので、EFLAGS を読むブロックが入口で呼ぶ。
//!
//! export `call(module, state, budget) -> code` は呼び口: ホストの Wasm (sake_node.wasm) がブロックを、
//! 言語の境 (JavaScript) を越えずに呼ぶ ([`CALL_EXPORT`])。ホストの Wasm はブロックの `run` を直に呼べない
//! (ブロックは別の Instance で、呼び先は実行の途中で増える)。JavaScript で受けて呼ぶと、ブロックに入るたびに
//! Wasm → JavaScript → Wasm と境を越え、実行量 (i64) は BigInt に、状態の記憶は JavaScript の配列の写しになる。
//! `call` は、ブロックの `run` を置いた表 `env.blocks` の欄 `module` が表の外か空なら [`MISSING`] を返し (何も写さない)、
//! そうでなければホストの記憶 `env.guest` の `state` から [`abi::STATE_BYTES`] バイトを状態の記憶の 0 へ写し、欄の関数を
//! `run(budget)` として呼び、状態の記憶を `state` へ写し戻して返る理由の番号を返す。
//!
//! export `warm(module) -> 1 か 0` は初回呼び出し ([`WARM_EXPORT`]): V8 は関数を初めて呼ぶときにコンパイルする
//! (遅延コンパイル、`WebAssembly.Module`・`Instance` の時間には出ない)。ホストは読み込んだブロックを表に置いた直後に
//! `warm` を呼び、その費用を読み込みに数える (最初の実行やつなぎの呼び出しの中に紛れさせない)。`warm` は状態の記憶の
//! EFLAGS を TF だけにし遅延したフラグを消して ([`abi::LAZY_OP`] を 0)、欄の関数を `run(1)` として呼ぶ。ブロックは入口で
//! TF を見て何もせずに Interpret で返る (emit.rs と tier.rs の入口)。Interpret で返れば 1、他の理由なら 0 (ブロックが
//! 命令を実行した)、欄が表の外か空なら [`MISSING`]。状態の記憶は呼び口 `call` が呼ぶたびにホストの記憶から写し直すので、
//! 書き戻さない。
//!
//! import: 記憶 `env.state` (記憶 0、ブロックと同じ状態の記憶)、記憶 `env.guest` (記憶 1、ホストの記憶)、
//! 表 `env.links` (表 0) と表 `env.blocks` (表 1、ホストが欄を足すたびに伸ばす)。export: `flags`・`call`・`warm`。
//!
//! 64 ビットの番地のブロック ([`crate::wide`]) の `chain(remaining: i64, pc: i64)` は、欄と印の引き方が同じ形で、番地の幅と
//! 式の定数だけが違う ([`Key`])。そのつなぎの module ([`wide_module`]) は `call`・`warm` を export する。`call` が写すのは、その CPU の
//! 状態の記憶の長さ。64 ビットのブロックは TF を見ないので、`warm` は実行量 0 で呼び、ブロックは入口で何もせずに Short で返る。

use std::borrow::Cow;

use wasm_encoder::{BlockType, CodeSection, Encode as _, ElementSection, Elements, EntityType, ExportKind, ExportSection, FunctionSection, ImportSection, Instruction, Module, RefType, StartSection, TableType, TypeSection, ValType};

use crate::abi::{self, LINK_SLOTS};

pub use crate::flags::{FLAGS_MAX_VALUES, Formula, formula, function as flags_function};

mod bodies;
pub(crate) use self::bodies::Key;
use self::bodies::{warm_body, call_body, chain_body, fill_body, miss_body};

/// `flags` の関数の本体 (局所変数の宣言と命令)。式を組み立てるのは、どのエンジンでも同じ仕事なので、ビルドの
/// ときに build.rs が [`crate::flags::function`] で作る (エンジンを作るたびの約 93 万命令が無くなる)。
pub const FLAGS_BODY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/flags.wasm"));

/// 遅延したフラグを作る関数の export の名前 (ブロックは `env.flags` として import する)。
pub const FLAGS_EXPORT: &str = "flags";
/// `flags` の型 (演算の番号, a, b, 前の EFLAGS) -> EFLAGS。
pub const FLAGS_PARAMS: [ValType; 4] = [ValType::I32; 4];
/// `flags` の結果の型。
pub const FLAGS_RESULTS: [ValType; 1] = [ValType::I32];
/// `flags` の型の番号 (この module の中)。
const FLAGS_TYPE: u32 = 3;

/// 呼び口の export の名前。
pub const CALL_EXPORT: &str = "call";
/// `call` の型 (ブロックの番号, ホストの記憶の中の状態の記憶の位置, 実行量) -> 返る理由の番号 (欄が無ければ [`MISSING`])。
pub const CALL_PARAMS: [ValType; 3] = [ValType::I32, ValType::I32, ValType::I64];
/// `call` の結果の型。
pub const CALL_RESULTS: [ValType; 1] = [ValType::I32];
/// `call` が、欄が表の外か空のときに返す番号。
pub const MISSING: i32 = -1;
/// `call` の型の番号 (この module の中)。
const CALL_TYPE: u32 = 1;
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
const WARM_TYPE: u32 = 2;
/// `warm` の引数: ブロックの番号 (i32)。
const WARM_MODULE: u32 = 0;
/// ブロックを置いていないつなぎの表の欄の関数の export の名前。型はブロックの `run` と同じで、何もせずに Next を返す。
/// つなぎの表の欄は空にしない: module は読み込むときに全ての欄をこの関数にし、実行器は欄を外すときにこの関数へ戻す
/// (`chain` は欄が空かを確かめない。V8 の `table.get` はブロックを移るたびに呼ぶには高い)。
pub const MISS_EXPORT: &str = "miss";
/// 始まりの関数の型 () -> () の番号 (この module の中)。
const START_TYPE: u32 = 4;
/// 状態の記憶 (記憶の番号)。
const STATE_MEMORY: u32 = 0;
/// ホストの記憶 (記憶の番号)。
const GUEST_MEMORY: u32 = 1;
/// つなぎの表 (表の番号)。
const LINKS: u32 = 0;
/// ブロックの `run` を置く表 (表の番号)。
const BLOCKS: u32 = 1;

/// ブロックの `run` の型の番号 (この module の中、`return_call_indirect` が使う)。
const RUN_TYPE: u32 = 0;
/// 引数: 残りの実行量 (i64)。
const REMAINING: u32 = 0;
/// 引数: 次の番地 (32 ビットなら i32、64 ビットなら i64)。
const PC: u32 = 1;
/// 局所変数: 欄の番号 (i32)。
const SLOT: u32 = 2;

/// ブロックの `chain` の型 (残りの実行量, 次の EIP) -> 返る理由。
pub(crate) const PARAMS: [ValType; 2] = [ValType::I64, ValType::I32];
/// `chain` の結果の型。
pub(crate) const RESULTS: [ValType; 1] = [ValType::I32];

/// つなぎの表の型 (実行器が作る表と、この module の import が同じ型であること)。
///
/// # 契約
/// - 後: つなぎの表の型 (funcref、LINK_SLOTS 欄で大きさは固定) @test(blocks_and_the_chain_module_share_the_link_table)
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

/// 64 ビットの番地のブロックの `chain` の型 (残りの実行量, 次の番地) -> 返る理由 ([`RESULTS`])。
pub(crate) const WIDE_PARAMS: [ValType; 2] = [ValType::I64; 2];

/// 64 ビットの CPU `I` のブロックのつなぎの module。
///
/// # 契約
/// - 拒む: 状態の記憶の長さが 32 ビットに収まらなければ `None`
/// - 後: つなぎの表 `env.links` とブロックの表 `env.blocks` を import し、`I` の状態の記憶を写す `call` と、実行量 0 で呼ぶ `warm` を export する module @test(x64_runs_match_the_reference_at_every_budget) @test(the_wide_module_calls_with_the_state_of_its_cpu)
#[must_use]
pub fn wide_module<I: crate::wide::dispatch::Arch>() -> Option<Vec<u8>> {
    Some(assemble(Key::Wide, u32::try_from(I::BLANK.as_ref().len()).ok()?))
}

/// つなぎの module。
///
/// # 契約
/// - 後: つなぎの module: 始まりに `env.links` の全ての欄を Next の関数にし、`flags` は遅延したフラグから EFLAGS を作り、`call` は表 `env.blocks` のブロックを状態の記憶を写して呼び、`warm` は TF だけを立ててブロックを一度呼ぶ (初回呼び出し)。@test(blocks_and_the_chain_module_share_the_link_table) @test(the_first_call_runs_the_block_with_only_the_trap_flag) @test(chained_calls_returns_and_jumps_match_at_every_budget) @test(the_caller_copies_the_state_around_the_block_it_calls)
#[must_use]
pub fn module() -> Vec<u8> {
    assemble(Key::Narrow, abi::STATE_BYTES)
}

/// ブロックの module の関数 `chain` の code section の一つ分 (大きさと本体)。`run` は `run` の型の番号。
///
/// # 契約
/// - 後: 実行量が残り、PC の欄 (abi::Linked::slot と同じ式) かその相方の欄 (abi::link_partner と同じ式) の印が PC なら、その欄の関数へ末尾呼び出しで移り、そうでなければ Next を返す関数 @test(chained_calls_returns_and_jumps_match_at_every_budget) @test(x64_runs_match_the_reference_at_every_budget) @test(two_blocks_on_one_slot_both_stay_linked)
pub(crate) fn chain_entry(key: Key, run: u32) -> Vec<u8> {
    let mut entry = Vec::new();
    chain_body(key, run).encode(&mut entry);
    entry
}

/// `call` が状態の記憶の `state_bytes` バイトを写す、つなぎの module。
fn assemble(key: Key, state_bytes: u32) -> Vec<u8> {
    let mut types = TypeSection::new();
    types.ty().function([ValType::I64], [ValType::I32]);
    types.ty().function(CALL_PARAMS, CALL_RESULTS);
    types.ty().function(WARM_PARAMS, WARM_RESULTS);
    types.ty().function(FLAGS_PARAMS, FLAGS_RESULTS);
    types.ty().function([], []);
    let mut imports = ImportSection::new();
    crate::emit::import_memories(&mut imports);
    imports.import("env", "links", EntityType::Table(table_type()));
    imports.import("env", "blocks", EntityType::Table(blocks_table_type()));
    let mut functions = FunctionSection::new();
    functions.function(CALL_TYPE);
    functions.function(WARM_TYPE);
    let mut exports = ExportSection::new();
    exports.export(CALL_EXPORT, ExportKind::Func, 0);
    exports.export(WARM_EXPORT, ExportKind::Func, 1);
    let mut code = CodeSection::new();
    code.function(&call_body(state_bytes));
    code.function(&warm_body(key));
    let miss = match key {
        Key::Narrow => {
            functions.function(FLAGS_TYPE);
            exports.export(FLAGS_EXPORT, ExportKind::Func, 2);
            code.raw(FLAGS_BODY);
            3
        }
        Key::Wide => 2,
    };
    functions.function(RUN_TYPE);
    exports.export(MISS_EXPORT, ExportKind::Func, miss);
    code.function(&miss_body());
    functions.function(START_TYPE);
    code.function(&fill_body(miss));
    // `ref.func` で指す関数は、要素の区画で宣言する。
    let mut elements = ElementSection::new();
    elements.declared(Elements::Functions(Cow::Borrowed(&[miss])));
    let mut module = Module::new();
    module.section(&types).section(&imports).section(&functions).section(&exports);
    module.section(&StartSection { function_index: miss.saturating_add(1) }).section(&elements).section(&code);
    module.finish()
}

/// 状態の記憶の EFLAGS が遅延していれば ([`abi::LAZY_OP`] が 0 でない)、`env.flags` (関数 `function`) で作って
/// 局所変数 `flags` に置き、記憶も作った EFLAGS にして遅延を消す。baseline のブロックは EFLAGS を値として
/// 読み書きするので、入口で必ず作る。
///
/// # 契約
/// - 前: 局所変数 `flags` は記憶の EFLAGS の欄の値 @caller
/// - 後: 遅延していれば、局所変数 `flags` と記憶の EFLAGS の欄を作った EFLAGS にし、LAZY_OP を 0 にする命令を足す @test(every_kind_of_instruction_runs_the_same_as_the_reference)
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
