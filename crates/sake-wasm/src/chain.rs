//! つなぎの module: ブロックが Next で抜けるときに末尾呼び出しする `chain(remaining, eip) -> code`
//! を一つだけ持つ module。
//!
//! つなぎの表 `env.links` (funcref の表、[`LINK_SLOTS`] 欄) を import するのはこの module だけで、
//! ブロックは表を import せずに `env.chain` を末尾呼び出しする (`return_call`)。V8 は表を import する
//! Instance ごとに表の大きさの分の仕事をし、表を import した Instance の数だけ `Table.set` が重くなる
//! (docs/measurements.md「つなぎの表を一つの module に持たせる」)。表を一つの Instance に閉じれば、
//! ブロックの Instance は表の大きさにも、それまでに作った Instance の数にも依らない。
//!
//! `chain` は、残りの実行量 `remaining` が 0 でなく、`eip` の欄 ([`abi::link_slot`]) の印
//! (状態の記憶の [`LINK_TAGS`] から) が `eip` で、欄に関数があれば、`remaining` でその関数へ末尾呼び出し
//! (`return_call_indirect`) で移る。どれかが欠ければ [`Code::Next`] を返す (ブロックは Next で抜けた
//! ときだけ `chain` を呼ぶので、つながらなければそのまま Next で返る)。
//!
//! import: 記憶 `env.state` (ブロックと同じ状態の記憶) と表 `env.links`。export: `chain`。

use wasm_encoder::{
    BlockType, CodeSection, EntityType, ExportKind, ExportSection, Function, FunctionSection, ImportSection, Instruction,
    Module, RefType, TableType, TypeSection, ValType,
};

use crate::abi::{self, Code, LINK_SLOTS, LINK_TAGS};

/// export する関数の名前 (ブロックは `env.chain` として import する)。
pub const EXPORT: &str = "chain";

/// `chain` の型の番号 (この module の中)。
const CHAIN_TYPE: u32 = 0;
/// ブロックの `run` の型の番号 (この module の中、`return_call_indirect` が使う)。
const RUN_TYPE: u32 = 1;
/// 引数: 残りの実行量 (i64)。
const REMAINING: u32 = 0;
/// 引数: 次の EIP (i32)。
const EIP: u32 = 1;
/// 局所変数: 欄の番号 (i32)。
const SLOT: u32 = 2;

/// ブロックが import する `chain` の型 (残りの実行量, 次の EIP) -> 返る理由。
pub const PARAMS: [ValType; 2] = [ValType::I64, ValType::I32];
/// `chain` の結果の型。
pub const RESULTS: [ValType; 1] = [ValType::I32];

/// つなぎの表の型 (実行器が作る表と、この module の import が同じ型であること)。
///
/// # 契約
/// - 前: なし
/// - 後: つなぎの表の型 (funcref、LINK_SLOTS 欄で大きさは固定) @test(only_the_chain_module_imports_the_link_table)
#[must_use]
pub fn table_type() -> TableType {
    let slots = u64::from(LINK_SLOTS);
    TableType { element_type: RefType::FUNCREF, table64: false, minimum: slots, maximum: Some(slots), shared: false }
}

/// つながらないときに返す: Next。
///
/// # 契約
/// - 前: なし
/// - 後: Next の番号を返す命令を書く
/// - 変える: body
fn give_up(body: &mut Function) {
    body.instruction(&Instruction::I32Const(Code::Next.number()));
    body.instruction(&Instruction::Return);
}

/// つなぎの module。
///
/// # 契約
/// - 前: なし
/// - 後: つなぎの module: `chain(残りの実行量, 次の EIP)` は、実行量が残り、EIP の欄 (link_slot と同じ式) の印が同じ EIP で、欄に関数があれば、その関数へ末尾呼び出しで移り、そうでなければ Next を返す。表を import するのはこの module だけ @test(only_the_chain_module_imports_the_link_table) @test(chained_calls_returns_and_jumps_match_at_every_budget)
#[must_use]
pub fn module() -> Vec<u8> {
    let mut types = TypeSection::new();
    types.ty().function(PARAMS, RESULTS);
    types.ty().function([ValType::I64], [ValType::I32]);
    let mut imports = ImportSection::new();
    imports.import("env", "state", EntityType::Memory(crate::emit::SHARED_MEMORY));
    imports.import("env", "links", EntityType::Table(table_type()));
    let mut functions = FunctionSection::new();
    functions.function(CHAIN_TYPE);
    let mut exports = ExportSection::new();
    exports.export(EXPORT, ExportKind::Func, 0);
    let mut body = Function::new([(1, ValType::I32)]);
    // 実行量が尽きていれば移らない。
    body.instruction(&Instruction::LocalGet(REMAINING));
    body.instruction(&Instruction::I64Eqz);
    body.instruction(&Instruction::If(BlockType::Empty));
    give_up(&mut body);
    body.instruction(&Instruction::End);
    // 欄の番号 (abi::link_slot と同じ式) と、欄の印。
    body.instruction(&Instruction::LocalGet(EIP));
    body.instruction(&Instruction::I32Const(abi::LINK_HASH.cast_signed()));
    body.instruction(&Instruction::I32Mul);
    body.instruction(&Instruction::I32Const(abi::LINK_SHIFT.cast_signed()));
    body.instruction(&Instruction::I32ShrU);
    body.instruction(&Instruction::LocalTee(SLOT));
    body.instruction(&Instruction::I32Const(2));
    body.instruction(&Instruction::I32Shl);
    body.instruction(&Instruction::I32Load(crate::emit::at(LINK_TAGS, 2)));
    body.instruction(&Instruction::LocalGet(EIP));
    body.instruction(&Instruction::I32Ne);
    body.instruction(&Instruction::If(BlockType::Empty));
    give_up(&mut body);
    body.instruction(&Instruction::End);
    // 欄が空なら移らない。
    body.instruction(&Instruction::LocalGet(SLOT));
    body.instruction(&Instruction::TableGet(0));
    body.instruction(&Instruction::RefIsNull);
    body.instruction(&Instruction::If(BlockType::Empty));
    give_up(&mut body);
    body.instruction(&Instruction::End);
    body.instruction(&Instruction::LocalGet(REMAINING));
    body.instruction(&Instruction::LocalGet(SLOT));
    body.instruction(&Instruction::ReturnCallIndirect { type_index: RUN_TYPE, table_index: 0 });
    body.instruction(&Instruction::End);
    let mut code = CodeSection::new();
    code.function(&body);
    let mut module = Module::new();
    module.section(&types).section(&imports).section(&functions).section(&exports).section(&code);
    module.finish()
}
