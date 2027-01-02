//! レジスタとフラグだけを変える命令と、分岐の実行。失敗しない。

use sake_isa::Operands;
use crate::alu::{
    Joined, Turned,
    add_with_carry, crc32, divide, extend, extract, field_move, holds, logic_flags, multiply_high, shift, unary,
};
use crate::bits::{low32, wide};
use crate::inst::{AddSub, Branch, CompareWith, Data, Extend, FieldFill, JumpKind, Logic, MoveWide, Operand, Otherwise, SetFlags};
use crate::state::{Cpu, Gpr, Index, Nzcv, Size, untagged};

/// 二つ目のオペランドの値。
fn operand(cpu: &Cpu, size: Size, operand: Operand) -> u64 {
    match operand {
        Operand::Imm(value) => value,
        Operand::Shifted { reg, shift: kind, amount } => shift(kind, size, cpu.get(reg), amount),
        Operand::Extended { reg, extend: kind, amount } => extend(kind, cpu.get(reg), amount),
    }
}

/// 足し算か引き算の値とフラグ (引き算は、反転した値と 1 を足す)。
const fn add_or_sub(op: AddSub, size: Size, a: u64, b: u64) -> (u64, Nzcv) {
    match op {
        AddSub::Add => add_with_carry(size, Operands { a, b }, false),
        AddSub::Sub => add_with_carry(size, Operands { a, b: !b }, true),
    }
}

/// 値を計算する命令を実行する (PC は変えない)。
#[flux_rs::spec(fn(&mut Cpu, Data))]
pub(crate) fn execute(cpu: &mut Cpu, inst: Data) {
    match inst {
        Data::Address { rd, page, offset } => {
            let base = if page { cpu.pc & !0xFFF } else { cpu.pc };
            cpu.set(rd, Size::X, base.wrapping_add(offset));
        }
        Data::AddSub { op, size, flags, rd, rn, rhs } => {
            let result = add_or_sub(op, size, cpu.get(rn), operand(cpu, size, rhs));
            finish(cpu, size, flags, rd, result);
        }
        Data::AddSubCarry { op, size, flags, rd, rn, rm } => {
            let b = cpu.get(rm);
            let b = match op {
                AddSub::Add => b,
                AddSub::Sub => !b,
            };
            finish(cpu, size, flags, rd, add_with_carry(size, Operands { a: cpu.get(rn), b }, cpu.nzcv.c));
        }
        Data::Logic { op, size, flags, invert, rd, rn, rhs } => {
            let (a, b) = (cpu.get(rn), operand(cpu, size, rhs));
            let b = if invert { !b } else { b };
            let value = match op {
                Logic::And => a & b,
                Logic::Orr => a | b,
                Logic::Eor => a ^ b,
            };
            finish(cpu, size, flags, rd, (value, logic_flags(size, value)));
        }
        Data::MoveWide { op, size, rd, imm, shift } => {
            let placed = imm.wrapping_shl(shift);
            let value = match op {
                MoveWide::Not => !placed,
                MoveWide::Zero => placed,
                MoveWide::Keep => (cpu.get(rd) & !0xFFFF_u64.wrapping_shl(shift)) | placed,
            };
            cpu.set(rd, size, value);
        }
        Data::Bitfield { fill, size, rd, rn, immr, imms } => {
            let source = cpu.get(rn);
            let masks = field_move(size, Turned { immr, imms });
            let rotated = shift(crate::inst::Shift::Ror, size, source, immr);
            let value = match fill {
                FieldFill::Zero => rotated & masks.copied & masks.span,
                FieldFill::Sign => {
                    let sign = if source.wrapping_shr(imms) & 1 == 1 { !masks.span } else { 0 };
                    (rotated & masks.copied & masks.span) | sign
                }
                FieldFill::Keep => {
                    let moved = masks.copied & masks.span;
                    (cpu.get(rd) & !moved) | (rotated & moved)
                }
            };
            cpu.set(rd, size, value);
        }
        Data::Extract { size, rd, rn, rm, lsb } => cpu.set(rd, size, extract(size, Joined { high: cpu.get(rn), low: cpu.get(rm) }, lsb)),
        Data::ShiftBy { shift: kind, size, rd, rn, rm } => {
            cpu.set(rd, size, shift(kind, size, cpu.get(rn), low32(cpu.get(rm))));
        }
        Data::Divide { sign, size, rd, rn, rm } => cpu.set(rd, size, divide(size, sign, Operands { a: cpu.get(rn), b: cpu.get(rm) })),
        Data::Crc { poly, width, rd, rn, rm } => {
            cpu.set(rd, Size::W, wide(crc32(poly, width, low32(cpu.get(rn)), cpu.get(rm))));
        }
        Data::Unary { op, size, rd, rn } => cpu.set(rd, size, unary(op, size, cpu.get(rn))),
        Data::MultiplyAdd { op, size, rd, rn, rm, ra } => {
            let product = cpu.get(rn).wrapping_mul(cpu.get(rm));
            cpu.set(rd, size, accumulate(op, cpu.get(ra), product));
        }
        Data::MultiplyAddLong { op, sign, rd, rn, rm, ra } => {
            let kind = if sign.is_signed() { Extend::Sxtw } else { Extend::Uxtw };
            let product = extend(kind, cpu.get(rn), 0).wrapping_mul(extend(kind, cpu.get(rm), 0));
            cpu.set(rd, Size::X, accumulate(op, cpu.get(ra), product));
        }
        Data::MultiplyHigh { sign, rd, rn, rm } => cpu.set(rd, Size::X, multiply_high(sign, Operands { a: cpu.get(rn), b: cpu.get(rm) })),
        Data::Select { otherwise, size, cond, rd, rn, rm } => {
            let value = if holds(cond, cpu.nzcv) {
                cpu.get(rn)
            } else {
                let value = cpu.get(rm);
                match otherwise {
                    Otherwise::Same => value,
                    Otherwise::Increment => value.wrapping_add(1),
                    Otherwise::Invert => !value,
                    Otherwise::Negate => value.wrapping_neg(),
                }
            };
            cpu.set(rd, size, value);
        }
        Data::Compare { op, size, cond, rn, rhs, otherwise } => {
            let b = match rhs {
                CompareWith::Reg(reg) => cpu.get(reg),
                CompareWith::Imm(value) => value,
            };
            cpu.nzcv = if holds(cond, cpu.nzcv) { add_or_sub(op, size, cpu.get(rn), b).1 } else { otherwise };
        }
    }
}

/// 結果とフラグを書く。
#[flux_rs::spec(fn(&mut Cpu, Size, SetFlags, Gpr, (u64, Nzcv)))]
fn finish(cpu: &mut Cpu, size: Size, flags: SetFlags, rd: Gpr, result: (u64, Nzcv)) {
    cpu.set(rd, size, result.0);
    match flags {
        SetFlags::Keep => {}
        SetFlags::Write => cpu.nzcv = result.1,
    }
}

/// 積を足すか引く。
const fn accumulate(op: AddSub, base: u64, product: u64) -> u64 {
    match op {
        AddSub::Add => base.wrapping_add(product),
        AddSub::Sub => base.wrapping_sub(product),
    }
}

/// 分岐を実行する。
#[flux_rs::spec(fn(&mut Cpu, Branch))]
pub(super) fn branch(cpu: &mut Cpu, inst: Branch) {
    let next = cpu.pc.wrapping_add(4);
    let (taken, target, link) = match inst {
        Branch::Always { link, offset } => (true, cpu.pc.wrapping_add(offset), link),
        Branch::If { cond, offset } => (holds(cond, cpu.nzcv), cpu.pc.wrapping_add(offset), false),
        Branch::Compare { nonzero, size, rt, offset } => ((size.cut(cpu.get(rt)) != 0) == nonzero, cpu.pc.wrapping_add(offset), false),
        Branch::Test { nonzero, rt, bit, offset } => {
            ((cpu.get(rt).wrapping_shr(bit) & 1 == 1) == nonzero, cpu.pc.wrapping_add(offset), false)
        }
        Branch::Register { kind, rn } => (true, untagged(cpu.get(rn)), kind == JumpKind::Call),
    };
    if link {
        cpu.set(Gpr::X(Index::LR), Size::X, next);
    }
    cpu.pc = if taken { target } else { next };
}
