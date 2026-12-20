//! 遅延したフラグを作る関数 `flags(op, a, b, prior) -> eflags` の本体 ([`crate::chain`] の export)。
//!
//! 式は sake-ssa の [`sake_ssa::lazy::materialize`] (持ち上げと同じ式) をそのまま Wasm にしたもの。式を組み立てて
//! 簡約する仕事はどのエンジンでも同じなので、build.rs が `#[path]` でこのファイルを使い、ビルドのときに本体の
//! バイト列を作る。実行の中では作らない (試験が、組み込んだバイト列とこのファイルの作る本体が同じことを確かめる)。

use sake_cpu::integer::saturating_u32_from_usize;
use wasm_encoder::{BlockType, Function, Instruction, ValType};

/// `flags` の引数の局所変数: 演算の番号・a・b・前の EFLAGS。値はその後に置く。
const FLAGS_OP: u32 = 0;
/// 引数 a。
const FLAGS_A: u32 = 1;
/// 引数 b。
const FLAGS_B: u32 = 2;
/// 前の EFLAGS。
const FLAGS_PRIOR: u32 = 3;
/// 二度以上使う値を置く最初の局所変数。
const FLAGS_VALUES: u32 = 4;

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
        for operand in crate::ops::operands(block.node(value)?).into_iter().flatten() {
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
/// - 後: 演算の番号ごとの br_table で分け、各演算は二度以上使う値を局所変数へ計算してから statepoint の EFLAGS の式を返す関数。0 と知らない番号は prior @test(the_flags_function_matches_lazy_apply_for_every_op) @test(the_built_flags_body_is_what_the_flags_source_makes)
#[must_use]
pub fn function() -> Function {
    let mut body = Function::new([(FLAGS_MAX_VALUES, ValType::I32)]);
    let ops = sake_ssa::ir::LazyOp::ALL;
    // 一番外から: 演算の番号の最大の case のブロック … case 0 のブロック。
    for _ in 0..=ops.len() {
        body.instruction(&Instruction::Block(BlockType::Empty));
    }
    body.instruction(&Instruction::LocalGet(FLAGS_OP));
    let targets: Vec<u32> = (0..=saturating_u32_from_usize(ops.len())).collect();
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
                for instruction in crate::ops::widen(op) {
                    body.instruction(instruction);
                }
            }
            for instruction in crate::ops::bin(op) {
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

