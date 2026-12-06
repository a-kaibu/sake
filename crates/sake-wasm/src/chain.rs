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
//! もう一つの export `flags(op, a, b, prior) -> eflags` は、状態に置いた遅延したフラグ ([`abi::LAZY_OP`]) から
//! EFLAGS を作る。式は sake-ssa の [`sake_ssa::lazy::materialize`] (持ち上げと同じ式) をそのまま Wasm にした
//! もので、EFLAGS を読むブロックが入口で呼ぶ。
//!
//! import: 記憶 `env.state` (ブロックと同じ状態の記憶) と表 `env.links`。export: `chain` と `flags`。

use wasm_encoder::{
    BlockType, CodeSection, EntityType, ExportKind, ExportSection, Function, FunctionSection, ImportSection, Instruction,
    Module, RefType, TableType, TypeSection, ValType,
};

use crate::abi::{self, Code, LINK_SLOTS, LINK_TAGS};

/// export する関数の名前 (ブロックは `env.chain` として import する)。
pub const EXPORT: &str = "chain";
/// 遅延したフラグを作る関数の export の名前 (ブロックは `env.flags` として import する)。
pub const FLAGS_EXPORT: &str = "flags";
/// `flags` の型 (演算の番号, a, b, 前の EFLAGS) -> EFLAGS。
pub const FLAGS_PARAMS: [ValType; 4] = [ValType::I32; 4];
/// `flags` の結果の型。
pub const FLAGS_RESULTS: [ValType; 1] = [ValType::I32];
/// `flags` の型の番号 (この module の中)。
const FLAGS_TYPE: u32 = 2;
/// `flags` の引数の局所変数: 演算の番号・a・b・前の EFLAGS。値はその後に置く。
const FLAGS_OP: u32 = 0;
const FLAGS_A: u32 = 1;
const FLAGS_B: u32 = 2;
const FLAGS_PRIOR: u32 = 3;
const FLAGS_VALUES: u32 = 4;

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
    types.ty().function(FLAGS_PARAMS, FLAGS_RESULTS);
    let mut imports = ImportSection::new();
    imports.import("env", "state", EntityType::Memory(crate::emit::SHARED_MEMORY));
    imports.import("env", "links", EntityType::Table(table_type()));
    let mut functions = FunctionSection::new();
    functions.function(CHAIN_TYPE);
    functions.function(FLAGS_TYPE);
    let mut exports = ExportSection::new();
    exports.export(EXPORT, ExportKind::Func, 0);
    exports.export(FLAGS_EXPORT, ExportKind::Func, 1);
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
    code.function(&flags_function());
    let mut module = Module::new();
    module.section(&types).section(&imports).section(&functions).section(&exports).section(&code);
    module.finish()
}

/// 遅延したフラグの式で、二度以上使う値を置く局所変数の数の上限 (どの演算の式もこれ以下。試験が確かめる)。
pub const FLAGS_MAX_VALUES: u32 = 7;

/// 演算 `op` の EFLAGS の式: [`sake_ssa::lazy::materialize`] のブロックと、その statepoint の EFLAGS から辿れる
/// 値ごとの置き方 (`None` は使う所で式のまま書く、`Some(n)` は n 番目の局所変数)。
pub struct Formula {
    /// 式のブロック。
    pub block: sake_ssa::ir::Block,
    /// 値ごとの置き方 (辿れない値も `None`)。
    pub slots: Vec<Option<u32>>,
    /// EFLAGS の値。
    pub result: sake_ssa::ir::Value,
}

/// 演算 `op` の式と、値の置き方: EFLAGS から辿れる値のうち、二度以上使う計算する値 (定数と入口の値でない値)
/// だけを局所変数に置く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 式のブロックに statepoint が無いか、値の番号がブロックの外を指せば None (materialize は一つの statepoint の整ったブロックを作るので起きない)
/// - 後: materialize(op) と、statepoint の EFLAGS から辿れて二度以上使う、定数でも入口の値でもない値に 0 から順に番号を振った置き方 @test(every_lazy_formula_fits_the_flags_locals)
#[must_use]
pub fn formula(op: sake_ssa::ir::LazyOp) -> Option<Formula> {
    use sake_ssa::ir::Node;
    let block = sake_ssa::lazy::materialize(op);
    let result = block.steps.last()?.after.flags;
    let mut uses = vec![0u32; block.nodes.len()];
    let mut reached = vec![false; block.nodes.len()];
    let mut stack = vec![result];
    *uses.get_mut(result.index())? = 1;
    while let Some(value) = stack.pop() {
        let seen = reached.get_mut(value.index())?;
        if *seen {
            continue;
        }
        *seen = true;
        for operand in crate::tier::operands(block.node(value)?).into_iter().flatten() {
            let count = uses.get_mut(operand.index())?;
            *count = count.saturating_add(1);
            stack.push(operand);
        }
    }
    let mut next = 0u32;
    let mut slots = vec![None; block.nodes.len()];
    for (at, node) in block.nodes.iter().enumerate() {
        let computed = matches!(node, Node::Bin(..) | Node::Un(..) | Node::Select(..));
        if computed && reached.get(at).copied().unwrap_or(false) && uses.get(at).copied().unwrap_or(0) > 1 {
            *slots.get_mut(at)? = Some(next);
            next = next.saturating_add(1);
        }
    }
    Some(Formula { block, slots, result })
}

/// `flags(op, a, b, prior)`: 演算の番号 `op` ごとに [`formula`] の式を計算する。0 と知らない番号は `prior` を
/// そのまま返す。
///
/// # 契約
/// - 前: なし
/// - 後: 演算の番号ごとの br_table で分け、各演算は二度以上使う値を局所変数へ計算してから statepoint の EFLAGS の式を返す関数。0 と知らない番号は prior @test(the_flags_function_matches_lazy_apply_for_every_op)
fn flags_function() -> Function {
    let mut body = Function::new([(FLAGS_MAX_VALUES, ValType::I32)]);
    let ops = sake_ssa::ir::LazyOp::ALL;
    // 一番外から: 演算の番号の最大の case のブロック … case 0 のブロック。
    for _ in 0..=ops.len() {
        body.instruction(&Instruction::Block(BlockType::Empty));
    }
    body.instruction(&Instruction::LocalGet(FLAGS_OP));
    let targets: Vec<u32> = (0..=u32::try_from(ops.len()).unwrap_or(0)).collect();
    body.instruction(&Instruction::BrTable(targets.into(), 0));
    body.instruction(&Instruction::End);
    // case 0 (と知らない番号): 遅延していない。
    body.instruction(&Instruction::LocalGet(FLAGS_PRIOR));
    body.instruction(&Instruction::Return);
    for op in ops {
        body.instruction(&Instruction::End);
        if let Some(formula) = formula(op) {
            for (at, slot) in (0u32..).zip(&formula.slots) {
                if let Some(slot) = slot {
                    expression(&mut body, &formula, sake_ssa::ir::Value(at), true);
                    body.instruction(&Instruction::LocalSet(FLAGS_VALUES.saturating_add(*slot)));
                }
            }
            expression(&mut body, &formula, formula.result, true);
            body.instruction(&Instruction::Return);
        }
    }
    body.instruction(&Instruction::LocalGet(FLAGS_PRIOR));
    body.instruction(&Instruction::End);
    body
}

/// 式の値を積む所 (割り算の Wasm を [`crate::divide::wide`] で積む)。
struct Expression<'a> {
    /// 関数の本体。
    body: &'a mut Function,
    /// 式。
    formula: &'a Formula,
}

impl crate::divide::Stack for Expression<'_> {
    fn value(&mut self, value: sake_ssa::ir::Value) {
        expression(self.body, self.formula, value, false);
    }

    fn op(&mut self, instruction: Instruction<'static>) {
        self.body.instruction(&instruction);
    }
}

/// 遅延したフラグの式の値 `value` を積む: 局所変数に置いた値は (`top` で計算するときを除いて) 読み、他は
/// 式のまま書く。
///
/// # 契約
/// - 前: なし
/// - 後: 値 `value` を積む命令: 入口の A・B・EFLAGS は引数、他のレジスタと基底は 0、局所変数に置いた値 (top でなければ) はその局所変数、他は使う値を積んでから演算
/// - 変える: body
fn expression(body: &mut Function, formula: &Formula, value: sake_ssa::ir::Value, top: bool) {
    use sake_ssa::ir::{Input, Node, Un};
    if !top && let Some(slot) = formula.slots.get(value.index()).copied().flatten() {
        body.instruction(&Instruction::LocalGet(FLAGS_VALUES.saturating_add(slot)));
        return;
    }
    let Some(node) = formula.block.node(value) else {
        body.instruction(&Instruction::Unreachable);
        return;
    };
    match node {
        Node::Const(k) => {
            body.instruction(&Instruction::I32Const(k.cast_signed()));
        }
        Node::Input(Input::Reg(reg)) if reg == sake_ssa::lazy::A => {
            body.instruction(&Instruction::LocalGet(FLAGS_A));
        }
        Node::Input(Input::Reg(reg)) if reg == sake_ssa::lazy::B => {
            body.instruction(&Instruction::LocalGet(FLAGS_B));
        }
        Node::Input(Input::Flags) => {
            body.instruction(&Instruction::LocalGet(FLAGS_PRIOR));
        }
        // 式は a・b・前の EFLAGS だけを使う (他のレジスタは入口の値のまま statepoint に残るだけ)。
        Node::Input(Input::Reg(_) | Input::FsBase | Input::GsBase) | Node::Load(_) => {
            body.instruction(&Instruction::I32Const(0));
        }
        Node::Bin(op, a, b) => {
            for operand in [a, b] {
                expression(body, formula, operand, false);
                for instruction in crate::tier::widen(op) {
                    body.instruction(instruction);
                }
            }
            for instruction in crate::tier::bin(op) {
                body.instruction(instruction);
            }
        }
        Node::Un(op, a) => {
            expression(body, formula, a, false);
            body.instruction(&match op {
                Un::Ctz => Instruction::I32Ctz,
                Un::Clz => Instruction::I32Clz,
            });
        }
        Node::Select(c, a, b) => {
            expression(body, formula, a, false);
            expression(body, formula, b, false);
            expression(body, formula, c, false);
            body.instruction(&Instruction::Select);
        }
        Node::Wide(op, hi, lo, divisor) => crate::divide::wide(&mut Expression { body, formula }, op, hi, lo, divisor),
    }
}

/// 状態の記憶の EFLAGS が遅延していれば ([`abi::LAZY_OP`] が 0 でない)、`env.flags` (関数 `function`) で作って
/// 局所変数 `flags` に置き、記憶も作った EFLAGS にして遅延を消す。baseline のブロックは EFLAGS を値として
/// 読み書きするので、入口で必ず作る。
///
/// # 契約
/// - 前: 局所変数 `flags` は記憶の EFLAGS の欄の値 @caller
/// - 後: 遅延していれば、局所変数 `flags` と記憶の EFLAGS の欄を作った EFLAGS にし、LAZY_OP を 0 にする命令を足す @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: body.bytes, body.depth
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
