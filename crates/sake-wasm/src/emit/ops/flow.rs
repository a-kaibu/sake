//! スタック・フラグ・分岐・例外の命令。

use sake_cpu::alu::Cond;
use sake_cpu::inst::{FlagOp, LoopKind, Place, Seg, Target, Trap, Value};
use sake_cpu::{Flags, Part, Reg, RegRef, Width};
use wasm_encoder::Instruction;

use super::{LAHF, PUSHAD, accumulator, accumulator_high};
use crate::abi::{Code, Import, SCRATCH};
use crate::emit::{Emit, Local};

pub(super) fn push(e: &mut Emit, eip: u32, src: Value) {
    let value = e.value(Width::W32, src, eip);
    e.push(value, eip);
    e.commit();
}

pub(super) fn pop(e: &mut Emit, eip: u32, dst: Place) {
    let value = e.pop(eip);
    match dst {
        Place::Reg(reg) => e.set_part(reg, value),
        // メモリの宛先のアドレスは、ESP を進めた後の値で計算する。
        Place::Mem(mem) => {
            let addr = e.address(mem, true);
            e.store(Width::W32, addr, value, eip);
        }
    }
    e.commit();
}

pub(super) fn pushad(e: &mut Emit, eip: u32) {
    e.old_reg(Reg::Esp);
    e.konst(32);
    e.op(Instruction::I32Sub);
    let esp = e.keep();
    for (slot, reg) in (0u32..).zip(PUSHAD) {
        e.konst(0);
        e.old_reg(reg);
        e.op(Instruction::I32Store(crate::emit::at(SCRATCH.saturating_add(slot.saturating_mul(4)), 2)));
    }
    e.block_transfer(Import::Store, esp, 32, eip);
    e.set_reg(Reg::Esp, esp);
    e.commit();
}

pub(super) fn popad(e: &mut Emit, eip: u32) {
    e.old_reg(Reg::Esp);
    let esp = e.keep();
    e.block_transfer(Import::Load, esp, 32, eip);
    for (slot, reg) in (0u32..).zip(PUSHAD) {
        e.konst(0);
        e.op(Instruction::I32Load(crate::emit::at(SCRATCH.saturating_add(slot.saturating_mul(4)), 2)));
        let value = e.keep();
        e.set_reg(reg, value);
    }
    // 積んであった ESP は捨てる。
    e.get(esp);
    e.konst(32);
    e.op(Instruction::I32Add);
    let after = e.keep();
    e.set_reg(Reg::Esp, after);
    e.commit();
}

pub(super) fn pushfd(e: &mut Emit, eip: u32) {
    e.old_flags();
    e.call(Import::Pushed);
    let value = e.keep();
    e.push(value, eip);
    e.commit();
}

pub(super) fn popfd(e: &mut Emit, eip: u32, next: u32) {
    let value = e.pop(eip);
    let flags = e.shadow_flags();
    e.old_flags();
    e.get(value);
    e.call(Import::Popped);
    e.set(flags);
    e.commit();
    // TF が変わったかもしれない。ブロックを終えて、次の命令の前に確かめ直す。
    e.exit(Code::Next, next);
}

pub(super) fn lahf(e: &mut Emit) {
    e.old_flags();
    e.konst(LAHF);
    e.op(Instruction::I32And);
    e.konst(2);
    e.op(Instruction::I32Or);
    let low = e.keep();
    e.set_part(RegRef { reg: Reg::Eax, part: Part::High8 }, low);
    e.commit();
}

pub(super) fn sahf(e: &mut Emit) {
    e.old_part(RegRef { reg: Reg::Eax, part: Part::High8 });
    let ah = e.keep();
    e.konst(LAHF);
    let mask = e.keep();
    e.apply(mask, ah);
    e.commit();
}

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

pub(super) fn extend(e: &mut Emit, narrow: bool) {
    let (from, to) = if narrow { (Width::W8, Width::W16) } else { (Width::W16, Width::W32) };
    e.old_part(accumulator(from));
    e.op(if narrow { Instruction::I32Extend8S } else { Instruction::I32Extend16S });
    let value = e.keep();
    e.set_part(accumulator(to), value);
    e.commit();
}

pub(super) fn sign_split(e: &mut Emit, narrow: bool) {
    let width = if narrow { Width::W16 } else { Width::W32 };
    e.konst(width.mask());
    e.konst(0);
    e.old_part(accumulator(width));
    e.konst(width.sign());
    e.op(Instruction::I32And);
    e.op(Instruction::Select);
    let value = e.keep();
    e.set_part(accumulator_high(width), value);
    e.commit();
}

pub(super) fn xlat(e: &mut Emit, eip: u32, seg: Seg) {
    e.segment(seg);
    e.old_reg(Reg::Ebx);
    e.old_part(accumulator(Width::W8));
    e.op(Instruction::I32Add);
    e.op(Instruction::I32Add);
    let addr = e.keep();
    let value = e.load(Width::W8, addr, eip);
    e.set_part(accumulator(Width::W8), value);
    e.commit();
}

pub(super) fn call(e: &mut Emit, eip: u32, next: u32, target: Target) {
    let target = target_of(e, target, eip);
    e.konst(next);
    let back = e.keep();
    e.push(back, eip);
    e.commit();
    e.exit_at(Code::Next, target);
}

pub(super) fn jmp(e: &mut Emit, eip: u32, target: Target) {
    let target = target_of(e, target, eip);
    e.commit();
    e.exit_at(Code::Next, target);
}

pub(super) fn jcc(e: &mut Emit, next: u32, cond: Cond, target: u32) {
    let taken = e.cond(cond);
    e.konst(target);
    let then = e.keep();
    e.branch(taken, then, next);
}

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

pub(super) fn leave(e: &mut Emit, eip: u32) {
    e.old_reg(Reg::Ebp);
    let ebp = e.keep();
    e.set_reg(Reg::Esp, ebp);
    let value = e.pop(eip);
    e.set_reg(Reg::Ebp, value);
    e.commit();
}

pub(super) fn trap(e: &mut Emit, eip: u32, next: u32, trap: Trap) {
    match trap {
    Trap::DivideError(_) | Trap::InvalidOpcode | Trap::Privileged | Trap::TooLong => {
        e.trap(trap);
        e.exit(Code::Trap, eip);
    }
    Trap::Breakpoint | Trap::Overflow | Trap::Interrupt(_) | Trap::SingleStep => {
        e.commit();
        e.trap(trap);
        e.exit(Code::Trap, next);
    }
    }
}

pub(super) fn into_overflow(e: &mut Emit, next: u32) {
    e.commit();
    e.old_flag(Flags::OF);
    e.open_if();
    e.trap(Trap::Overflow);
    e.exit(Code::Trap, next);
    e.close();
    e.exit(Code::Next, next);
}

fn target_of(e: &mut Emit, target: Target, eip: u32) -> Local {
    match target {
        Target::Direct(addr) => {
            e.konst(addr);
            e.keep()
        }
        Target::Indirect(place) => e.read(Width::W32, place, eip),
    }
}

pub(super) fn looping(e: &mut Emit, next: u32, kind: LoopKind, target: u32) {
    let taken = match kind {
        LoopKind::Jecxz => {
            e.old_reg(Reg::Ecx);
            e.op(Instruction::I32Eqz);
            e.keep()
        }
        LoopKind::Loop | LoopKind::Loope | LoopKind::Loopne => {
            e.old_reg(Reg::Ecx);
            e.konst(1);
            e.op(Instruction::I32Sub);
            let ecx = e.keep();
            e.set_reg(Reg::Ecx, ecx);
            e.get(ecx);
            e.konst(0);
            e.op(Instruction::I32Ne);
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
