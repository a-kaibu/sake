//! 一つのブロックのモジュールの組み立てと、その部品。

use sake_num::{Absent, OrAbsent as _};
use crate::body::Body;
use crate::head::Head;
use sake_cpu::inst::Inst;
use sake_cpu::Flags;
use wasm_encoder::{BlockType, Instruction, TypeSection, ValType};
use crate::abi::{self, Code, Import};
use crate::emit::ops;
use super::{CODE, EXIT_EIP, Emit, FIRST_REG, FLAGS, STEPS, at, wrap};

/// 翻訳した命令の列 (`eip`、命令) から module を作る。`end` はブロックの後の EIP。
///
/// # 契約
/// - 後: 命令の列 `insts` の baseline の module: TF が立っていれば何もせず Interpret、命令ごとに参照実行器と同じ意味、終わりで Next とつなぎ。状態の記憶とレジスタ・EFLAGS を読み書きし、実行した命令の数を足す @test(every_kind_of_instruction_runs_the_same_as_the_reference)
pub(crate) fn module(head: &Head, insts: &[(u32, Inst)], end: u32) -> Vec<u8> {
    let mut emit = Emit::new();
    let start = insts.first().map(|(eip, _)| *eip).absent(Absent::Empty, end);
    let body = &mut emit.code;
    enter(body, start);
    // 記憶からレジスタとフラグを読む。
    for index in 0..8u32 {
        body.push(Instruction::I32Const(0));
        body.push(Instruction::I32Load(at(abi::REGS.saturating_add(index.saturating_mul(4)), 2)));
        body.push(Instruction::LocalSet(FIRST_REG.saturating_add(index)));
    }
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I32Load(at(abi::FLAGS, 2)));
    body.push(Instruction::LocalSet(FLAGS));
    crate::chain::materialize(body, FLAGS, head.flags());
    emit.op(Instruction::Block(BlockType::Empty));
    emit.old_flag(Flags::TF);
    emit.exit_if(Code::Interpret, start);
    for (eip, inst) in insts {
        let next = eip.wrapping_add(u32::from(inst.len));
        emit.begin(*eip);
        ops::instruction(&mut emit, *eip, next, inst.op);
    }
    emit.exit(Code::Next, end);
    emit.op(Instruction::End);

    let mut body = emit.code;
    for index in 0..8u32 {
        body.push(Instruction::I32Const(0));
        body.push(Instruction::LocalGet(FIRST_REG.saturating_add(index)));
        body.push(Instruction::I32Store(at(abi::REGS.saturating_add(index.saturating_mul(4)), 2)));
    }
    for (local, offset) in [(FLAGS, abi::FLAGS), (EXIT_EIP, abi::EIP)] {
        body.push(Instruction::I32Const(0));
        body.push(Instruction::LocalGet(local));
        body.push(Instruction::I32Store(at(offset, 2)));
    }
    let used = [Instruction::LocalGet(STEPS)];
    add_steps(&mut body, Counter::Baseline, &used);
    body.push(Instruction::LocalGet(CODE));
    body.push(Instruction::I32Const(Code::Next.number()));
    body.push(Instruction::I32Eq);
    body.push(Instruction::If(BlockType::Empty));
    chain(&mut body, EXIT_EIP, &used, head.chain());
    body.push(Instruction::End);
    body.push(Instruction::LocalGet(CODE));
    body.push(Instruction::End);
    wrap(head, &body, emit.max_temp.saturating_sub(STEPS.saturating_add(1)))
}

/// 入口: 状態の記憶の [`abi::RUNNING`] に、このブロックの先頭 `start` を書く。
#[flux_rs::spec(fn(&mut Body, u32) -> ())]
pub(crate) fn enter(body: &mut Body, start: u32) {
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I32Const(start.cast_signed()));
    body.push(Instruction::I32Store(at(abi::RUNNING, 2)));
}

/// 状態の記憶の、命令の数を数える欄。基本の段のブロックは [`Counter::Baseline`] へ、最適化の段の
/// ブロックは [`Counter::Optimized`] へだけ足す (全ての命令の数は二つの和)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Counter {
    /// 基本の段のブロックが実行した命令 ([`abi::BASELINE_STEPS`])。
    Baseline,
    /// 最適化の段のブロックが実行した命令 ([`abi::OPTIMIZED_STEPS`])。
    Optimized,
}

/// トラップ `trap` の種類と値を状態の記憶へ書く (解釈器・基本の層・最適化の層で同じ形)。
pub(crate) fn store_trap(body: &mut Body, trap: sake_cpu::inst::Trap) {
    let abi::TrapCode { kind, value } = abi::trap_code(trap);
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I32Const(kind));
    body.push(Instruction::I32Store(at(abi::TRAP_KIND, 2)));
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I32Const(value));
    body.push(Instruction::I32Store(at(abi::TRAP_VALUE, 2)));
}

/// 状態の記憶の `counter` の欄に、このブロックが実行した命令の数 (`used` が積む i64) を足す。
///
/// # 契約
/// - 後: 状態の記憶の `counter` の欄 (BASELINE_STEPS か OPTIMIZED_STEPS) に、`used` が積む命令の数を足す命令を足す @test(a_loop_mixing_tiers_counts_each_block_in_its_own_tier)
#[flux_rs::spec(fn(&mut Body, Counter, &[Instruction]) -> ())]
pub(crate) fn add_steps(body: &mut Body, counter: Counter, used: &[Instruction<'static>]) {
    let offset = match counter {
        Counter::Baseline => abi::BASELINE_STEPS,
        Counter::Optimized => abi::OPTIMIZED_STEPS,
    };
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I64Load(at(offset, 3)));
    body.extend(used.iter().cloned());
    body.push(Instruction::I64Add);
    body.push(Instruction::I64Store(at(offset, 3)));
}

/// ブロックの終わりまで実行して抜けるところ (状態は記憶へ書いた後): 残りの実行量と次の EIP (局所変数
/// `eip`) で、つなぎの module の `env.chain` ([`crate::chain`]) を末尾呼び出しする。`chain` は欄の印が
/// 同じ EIP で欄に関数があればその関数へ移り、でなければ Next を返す。`used` はこのブロックが実行した
/// 命令の数 (i64) を積む。`function` は `env.chain` の関数の番号 ([`Head::chain`])。
#[flux_rs::spec(fn(&mut Body, u32, &[Instruction], u32) -> ())]
pub(crate) fn chain(body: &mut Body, eip: u32, used: &[Instruction<'static>], function: u32) {
    body.push(Instruction::LocalGet(0));
    body.extend(used.iter().cloned());
    body.push(Instruction::I64Sub);
    body.push(Instruction::LocalGet(eip));
    body.push(Instruction::ReturnCall(function));
}

/// ブロックの import `import` の関数の型 (i32 の引数と結果) を `types` に足す。
pub(crate) fn import_type(types: &mut TypeSection, import: Import) {
    let (params, results) = import.arity();
    types.ty().function(vec![ValType::I32; usize::from(params)], vec![ValType::I32; usize::from(results)]);
}
