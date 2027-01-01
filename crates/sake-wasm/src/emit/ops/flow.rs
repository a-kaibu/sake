//! スタック・フラグ・分岐・例外の命令。

use sake_cpu::alu::Cond;
use sake_cpu::inst::{AddrSize, FlagOp, LoopKind, Seg, Target, Trap};
use sake_cpu::{Flags, Reg, RegRef, Width};
use wasm_encoder::Instruction;

use crate::abi::Code;
use crate::emit::{Emit, Local};

mod stack;
pub(super) use self::stack::{push, pop, pushad, popad, pushf, popf};

/// # 契約
/// - 後: LAHF の作用を書く: EFLAGS の下位 8 ビットを AH へ書く @test(every_kind_of_instruction_runs_the_same_as_the_reference)
pub(super) fn lahf(e: &mut Emit) {
    e.old_flags();
    e.konst(Flags::LAHF);
    e.op(Instruction::I32And);
    e.konst(2);
    e.op(Instruction::I32Or);
    let low = e.keep();
    e.set_part(RegRef::AH, low);
    e.commit();
}

/// # 契約
/// - 後: SAHF の作用を書く: AH を EFLAGS の SF・ZF・AF・PF・CF へ書く @test(every_kind_of_instruction_runs_the_same_as_the_reference)
pub(super) fn sahf(e: &mut Emit) {
    e.old_part(RegRef::AH);
    let ah = e.keep();
    e.konst(Flags::LAHF);
    let mask = e.keep();
    e.apply(mask, ah);
    e.commit();
}

/// # 契約
/// - 後: 旗の命令 `op` (CLC・STC・CMC・CLD・STD) の作用を書く @test(every_kind_of_instruction_runs_the_same_as_the_reference)
pub(super) fn flag(e: &mut Emit, op: FlagOp) {
    match op {
        FlagOp::Clc => e.apply_const(Flags::CF, 0),
        FlagOp::Stc => e.apply_const(Flags::CF, Flags::CF),
        FlagOp::Cld => e.apply_const(Flags::DF, 0),
        FlagOp::Std => e.apply_const(Flags::DF, Flags::DF),
        FlagOp::Cmc => {
            e.konst(Flags::CF);
            let mask = e.keep();
            e.old_flags();
            e.op(Instruction::I32Const(-1));
            e.op(Instruction::I32Xor);
            let value = e.keep();
            e.apply(mask, value);
        }
    }
    e.commit();
}

/// # 契約
/// - 後: CBW・CWDE の作用を書く (`narrow` なら AL を AX へ) @test(every_kind_of_instruction_runs_the_same_as_the_reference)
pub(super) fn extend(e: &mut Emit, narrow: bool) {
    let (from, to) = if narrow { (Width::W8, Width::W16) } else { (Width::W16, Width::W32) };
    e.old_part(RegRef::accumulator(from));
    e.op(if narrow { Instruction::I32Extend8S } else { Instruction::I32Extend16S });
    let value = e.keep();
    e.set_part(RegRef::accumulator(to), value);
    e.commit();
}

/// # 契約
/// - 後: CWD・CDQ の作用を書く (`narrow` なら AX の符号を DX へ) @test(every_kind_of_instruction_runs_the_same_as_the_reference)
pub(super) fn sign_split(e: &mut Emit, narrow: bool) {
    let width = if narrow { Width::W16 } else { Width::W32 };
    e.konst(width.mask());
    e.konst(0);
    e.old_part(RegRef::accumulator(width));
    e.konst(width.sign());
    e.op(Instruction::I32And);
    e.op(Instruction::Select);
    let value = e.keep();
    e.set_part(RegRef::accumulator_high(width), value);
    e.commit();
}

/// # 契約
/// - 後: XLAT の作用を書く: EBX + AL の番地のバイトを AL へ読む @test(every_kind_of_instruction_runs_the_same_as_the_reference)
#[flux_rs::spec(fn(&mut Emit, u32, Seg, AddrSize) -> ())]
pub(super) fn xlat(e: &mut Emit, eip: u32, seg: Seg, addr: AddrSize) {
    e.segment(seg);
    e.old_reg(Reg::Ebx);
    e.old_part(RegRef::accumulator(Width::W8));
    e.op(Instruction::I32Add);
    e.wrap(addr);
    e.op(Instruction::I32Add);
    let addr = e.keep();
    let value = e.load(Width::W8, addr, eip);
    e.set_part(RegRef::accumulator(Width::W8), value);
    e.commit();
}

/// # 契約
/// - 後: CALL の作用を書く: 戻り先 `next` を積み、行き先で Next で抜ける @test(every_kind_of_instruction_runs_the_same_as_the_reference)
#[flux_rs::spec(fn(&mut Emit, u32, u32, Target) -> ())]
pub(super) fn call(e: &mut Emit, eip: u32, next: u32, target: Target) {
    let target = target_of(e, target, eip);
    e.konst(next);
    let back = e.keep();
    e.push(back, eip);
    e.commit();
    e.exit_at(Code::Next, target);
}

/// # 契約
/// - 後: JMP の作用を書く: 行き先で Next で抜ける @test(every_kind_of_instruction_runs_the_same_as_the_reference)
#[flux_rs::spec(fn(&mut Emit, u32, Target) -> ())]
pub(super) fn jmp(e: &mut Emit, eip: u32, target: Target) {
    let target = target_of(e, target, eip);
    e.commit();
    e.exit_at(Code::Next, target);
}

/// # 契約
/// - 後: Jcc の作用を書く: 条件が成り立てば `target`、でなければ `next` で抜ける @test(every_kind_of_instruction_runs_the_same_as_the_reference)
#[flux_rs::spec(fn(&mut Emit, u32, Cond, u32) -> ())]
pub(super) fn jcc(e: &mut Emit, next: u32, cond: Cond, target: u32) {
    let taken = e.cond(cond);
    e.konst(target);
    let then = e.keep();
    e.branch(taken, then, next);
}

/// # 契約
/// - 後: RET の作用を書く: 戻り先を下ろし、ESP をさらに `pop` 進めて、戻り先で抜ける @test(every_kind_of_instruction_runs_the_same_as_the_reference)
#[flux_rs::spec(fn(&mut Emit, u32, u16) -> ())]
pub(super) fn ret(e: &mut Emit, eip: u32, pop: u16) {
    let back = e.pop(eip);
    e.next_reg(Reg::Esp);
    e.konst(u32::from(pop));
    e.op(Instruction::I32Add);
    let esp = e.keep();
    e.set_reg(Reg::Esp, esp);
    e.commit();
    e.exit_at(Code::Next, back);
}

/// # 契約
/// - 後: LEAVE の作用を書く: ESP を EBP にし、EBP を下ろす @test(every_kind_of_instruction_runs_the_same_as_the_reference)
#[flux_rs::spec(fn(&mut Emit, u32) -> ())]
pub(super) fn leave(e: &mut Emit, eip: u32) {
    e.old_reg(Reg::Ebp);
    let ebp = e.keep();
    e.set_reg(Reg::Esp, ebp);
    let value = e.pop(eip);
    e.set_reg(Reg::Ebp, value);
    e.commit();
}

/// # 契約
/// - 後: トラップの命令の作用を書く: トラップ `trap` を書き、Trap で抜ける。#DE・#UD・#GP・長すぎる命令・#MF・#XM は EIP を命令の先頭のまま、INT3・INTO・INT n・単一ステップは命令を完了して EIP を `next` にする @test(every_kind_of_instruction_runs_the_same_as_the_reference)
#[flux_rs::spec(fn(&mut Emit, u32, u32, Trap) -> ())]
pub(super) fn trap(e: &mut Emit, eip: u32, next: u32, trap: Trap) {
    match trap {
    Trap::DivideError(_)
    | Trap::InvalidOpcode
    | Trap::Privileged
    | Trap::TooLong
    | Trap::FloatError(_)
    | Trap::SimdError(_)
    | Trap::Protection => {
        e.trap(trap);
        e.exit(Code::Trap, eip);
    }
    Trap::Breakpoint | Trap::Overflow | Trap::Interrupt(_) | Trap::SingleStep | Trap::Int1 => {
        e.commit();
        e.trap(trap);
        e.exit(Code::Trap, next);
    }
    }
}

/// セグメントレジスタの MOV。セレクタは参照実行器の状態にあるので、命令の前で抜ける。
///
/// # 契約
/// - 後: 参照実行器に `eip` の命令から任せて抜けるコードが出力の後ろに付いた @test(every_kind_of_instruction_runs_the_same_as_the_reference)
#[flux_rs::spec(fn(&mut Emit, u32) -> ())]
pub(super) fn segment(e: &mut Emit, eip: u32) {
    e.exit(Code::Interpret, eip);
}

/// # 契約
/// - 後: INTO の作用を書く: OF が立っていれば #OF のトラップで `next` を EIP として抜ける @test(every_kind_of_instruction_runs_the_same_as_the_reference)
#[flux_rs::spec(fn(&mut Emit, u32) -> ())]
pub(super) fn into_overflow(e: &mut Emit, next: u32) {
    e.commit();
    e.old_flag(Flags::OF);
    e.open_if();
    e.trap(Trap::Overflow);
    e.exit(Code::Trap, next);
    e.close();
    e.exit(Code::Next, next);
}

/// # 契約
/// - 後: 分岐の行き先 `target` の局所変数 (間接なら命令の前の状態から読む) @test(every_kind_of_instruction_runs_the_same_as_the_reference)
#[flux_rs::spec(fn(&mut Emit, Target, u32) -> Local)]
fn target_of(e: &mut Emit, target: Target, eip: u32) -> Local {
    match target {
        Target::Direct(addr) => {
            e.konst(addr);
            e.keep()
        }
        Target::Indirect(place) => e.read(Width::W32, place, eip),
    }
}

/// # 契約
/// - 後: LOOP・LOOPE・LOOPNE・JECXZ の作用を書く: JECXZ 以外は ECX を減らし、成り立てば `target`、でなければ `next` で抜ける @test(every_kind_of_instruction_runs_the_same_as_the_reference)
#[flux_rs::spec(fn(&mut Emit, u32, LoopKind, u32, AddrSize) -> ())]
pub(super) fn looping(e: &mut Emit, next: u32, kind: LoopKind, target: u32, addr: AddrSize) {
    let taken = match kind {
        LoopKind::Jecxz => {
            e.old_part(addr.reg(Reg::Ecx));
            e.op(Instruction::I32Eqz);
            e.keep()
        }
        LoopKind::Loop | LoopKind::Loope | LoopKind::Loopne => {
            e.count_down(addr);
            match kind {
                LoopKind::Loope => {
                    e.old_flag(Flags::ZF);
                    e.op(Instruction::I32And);
                }
                LoopKind::Loopne => {
                    e.old_flag(Flags::ZF);
                    e.op(Instruction::I32Eqz);
                    e.op(Instruction::I32And);
                }
                LoopKind::Loop | LoopKind::Jecxz => {}
            }
            e.keep()
        }
    };
    e.konst(target);
    let then = e.keep();
    e.branch(taken, then, next);
}
