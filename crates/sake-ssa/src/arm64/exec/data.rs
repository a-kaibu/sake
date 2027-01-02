//! 整数の演算の命令: 加減算、論理、ビットの欄、抜き出し、積和。

use sake_arm64::alu::{Turned, field_move};
use sake_arm64::bits::ones;
use sake_arm64::inst::{AddSub, CompareWith, Data, Extend, FieldFill, Logic, MoveWide, Operand, Otherwise, SetFlags};
use sake_arm64::{Gpr, Size};
use crate::ir::{Bin, Value};
use super::{ArmExec};

impl ArmExec<'_> {
    /// 値を計算する命令。
    pub(super) fn data(&mut self, inst: Data) -> Option<()> {
        match inst {
            Data::Address { rd, page, offset } => {
                let base = if page { self.pc & !0xFFF } else { self.pc };
                let at = self.b.c(base.wrapping_add(offset));
                self.set(rd, Size::X, at);
            }
            Data::AddSub { op, size, flags, rd, rn, rhs } => self.add_sub(op, size, flags, rd, rn, rhs),
            Data::AddSubCarry { op, size, flags, rd, rn, rm } => {
                let (x, y) = (self.part(size, rn), self.reg(rm));
                let y = match op {
                    AddSub::Add => y,
                    AddSub::Sub => self.b.bin_c(Bin::Xor, y, u64::MAX),
                };
                let y = self.cut(size, y);
                let carry = self.now.flags.carry(self.b);
                let value = match flags {
                    SetFlags::Keep => {
                        let sum = self.b.bin(Bin::Add, x, y);
                        self.b.bin(Bin::Add, sum, carry)
                    }
                    SetFlags::Write => self.now.flags.add_carry(self.b, size, x, y, carry, None),
                };
                self.set(rd, size, value);
            }
            Data::Logic { op, size, flags, invert, rd, rn, rhs } => {
                let x = self.reg(rn);
                let y = self.operand(size, rhs);
                let y = if invert { self.b.bin_c(Bin::Xor, y, u64::MAX) } else { y };
                self.logic(op, size, flags, rd, [x, y]);
                if let (Gpr::Sp, Logic::And, false, Operand::Imm(mask)) = (rd, op, invert, rhs) {
                    self.now.sp_aligned = mask.is_multiple_of(16);
                }
            }
            Data::MoveWide { op, size, rd, imm, shift } => {
                let placed = imm.wrapping_shl(shift);
                let value = match op {
                    MoveWide::Not => self.b.c(!placed),
                    MoveWide::Zero => self.b.c(placed),
                    MoveWide::Keep => {
                        let old = self.reg(rd);
                        let kept = self.b.bin_c(Bin::And, old, !0xFFFF_u64.wrapping_shl(shift));
                        self.b.bin_c(Bin::Or, kept, placed)
                    }
                };
                self.set(rd, size, value);
            }
            Data::Bitfield { fill, size, rd, rn, immr, imms } => self.bitfield(fill, size, rd, rn, immr, imms),
            Data::Extract { size, rd, rn, rm, lsb } => self.extract(size, rd, rn, rm, lsb),
            Data::ShiftBy { shift, size, rd, rn, rm } => {
                let (value, amount) = (self.reg(rn), self.reg(rm));
                let amount = self.b.bin_n(Bin::And, amount, size.bits().wrapping_sub(1));
                let value = self.shift(shift, size, value, amount);
                self.set(rd, size, value);
            }
            Data::Divide { sign, size, rd, rn, rm } => self.divide(sign, size, rd, rn, rm),
            Data::Crc { poly, width, rd, rn, rm } => self.crc(poly, width, rd, rn, rm),
            Data::Unary { op, size, rd, rn } => self.unary(op, size, rd, rn),
            Data::MultiplyAdd { op, size, rd, rn, rm, ra } => {
                let (x, y) = (self.reg(rn), self.reg(rm));
                self.multiply_add(op, size, rd, ra, x, y);
            }
            Data::MultiplyAddLong { op, sign, rd, rn, rm, ra } => {
                let kind = if sign.is_signed() { Extend::Sxtw } else { Extend::Uxtw };
                let (x, y) = (self.reg(rn), self.reg(rm));
                let (x, y) = (self.extend(kind, x, 0), self.extend(kind, y, 0));
                self.multiply_add(op, Size::X, rd, ra, x, y);
            }
            Data::MultiplyHigh { sign, rd, rn, rm } => {
                let (x, y) = (self.reg(rn), self.reg(rm));
                let high = self.b.bin(if sign.is_signed() { Bin::MulHigh } else { Bin::MulHighU }, x, y);
                self.set(rd, Size::X, high);
            }
            Data::Select { otherwise, size, cond, rd, rn, rm } => {
                let holds = self.now.flags.holds(self.b, cond);
                let (then, other) = (self.reg(rn), self.reg(rm));
                let other = match otherwise {
                    Otherwise::Same => other,
                    Otherwise::Increment => self.b.bin_n(Bin::Add, other, 1),
                    Otherwise::Invert => self.b.bin_c(Bin::Xor, other, u64::MAX),
                    Otherwise::Negate => {
                        let zero = self.b.c(0);
                        self.b.bin(Bin::Sub, zero, other)
                    }
                };
                let value = self.b.select(holds, then, other);
                self.set(rd, size, value);
            }
            Data::Compare { op, size, cond, rn, rhs, otherwise } => {
                let holds = self.now.flags.holds(self.b, cond);
                let x = self.part(size, rn);
                let y = match rhs {
                    CompareWith::Reg(reg) => self.part(size, reg),
                    CompareWith::Imm(value) => self.b.c(value),
                };
                match op {
                    AddSub::Add => self.now.flags.add(self.b, size, x, y),
                    AddSub::Sub => self.now.flags.sub(self.b, size, x, y),
                };
                self.now.flags.unless(self.b, holds, otherwise);
            }
        }
        Some(())
    }

    /// 足し算・引き算。
    pub(super) fn add_sub(&mut self, op: AddSub, size: Size, flags: SetFlags, rd: Gpr, rn: Gpr, rhs: Operand) {
        let aligned = match rhs {
            Operand::Imm(offset) => size == Size::X && self.stays_aligned(rn, offset),
            Operand::Shifted { .. } | Operand::Extended { .. } => false,
        };
        let (x, y) = (self.reg(rn), self.operand(size, rhs));
        let value = match flags {
            SetFlags::Keep => self.b.bin(
                match op {
                    AddSub::Add => Bin::Add,
                    AddSub::Sub => Bin::Sub,
                },
                x,
                y,
            ),
            SetFlags::Write => {
                let (x, y) = (self.cut(size, x), self.cut(size, y));
                match op {
                    AddSub::Add => self.now.flags.add(self.b, size, x, y),
                    AddSub::Sub => self.now.flags.sub(self.b, size, x, y),
                }
            }
        };
        self.set(rd, size, value);
        if rd == Gpr::Sp {
            self.now.sp_aligned = aligned;
        }
    }

    /// ビットごとの演算。
    #[flux_rs::spec(fn(&mut Self, Logic, Size, SetFlags, Gpr, [Value; _]) -> ())]
    pub(super) fn logic(&mut self, op: Logic, size: Size, flags: SetFlags, rd: Gpr, [x, y]: [Value; 2]) {
        let value = self.b.bin(
            match op {
                Logic::And => Bin::And,
                Logic::Orr => Bin::Or,
                Logic::Eor => Bin::Xor,
            },
            x,
            y,
        );
        let value = self.cut(size, value);
        match flags {
            SetFlags::Keep => {}
            SetFlags::Write => self.now.flags.logic(self.b, size, value),
        }
        self.set(rd, size, value);
    }

    /// ビット欄の移動: 欄を下へ下ろすか、欄を上へ置く。
    #[flux_rs::spec(fn(&mut Self, FieldFill, Size, Gpr, Gpr, u32, u32))]
    pub(super) fn bitfield(&mut self, fill: FieldFill, size: Size, rd: Gpr, rn: Gpr, immr: u32, imms: u32) {
        let source = self.reg(rn);
        // 欄は imms - immr から下へ下ろした欄か、下の imms + 1 ビットを pos へ上げた欄。
        let lowers = imms >= immr;
        let pos = if lowers { 0 } else { size.bits().wrapping_sub(immr) };
        let value = match fill {
            FieldFill::Sign => {
                let up = 63u32.wrapping_sub(imms);
                let down = if lowers { up.wrapping_add(immr) } else { up.wrapping_sub(pos) };
                let top = self.by(Bin::Shl, source, up);
                self.by(Bin::Sar, top, down)
            }
            FieldFill::Zero | FieldFill::Keep => {
                let field = if lowers {
                    let down = self.by(Bin::Shr, source, immr);
                    self.b.bin_c(Bin::And, down, ones(imms.wrapping_sub(immr).wrapping_add(1)))
                } else {
                    let low = self.b.bin_c(Bin::And, source, ones(imms.wrapping_add(1)));
                    self.by(Bin::Shl, low, pos)
                };
                if fill == FieldFill::Zero {
                    field
                } else {
                    let masks = field_move(size, Turned { immr, imms });
                    let old = self.reg(rd);
                    let kept = self.b.bin_c(Bin::And, old, !(masks.copied & masks.span));
                    self.b.bin(Bin::Or, kept, field)
                }
            }
        };
        self.set(rd, size, value);
    }

    /// 二つのレジスタをつないだ値の途中。
    #[flux_rs::spec(fn(&mut Self, Size, Gpr, Gpr, Gpr, u32))]
    pub(super) fn extract(&mut self, size: Size, rd: Gpr, rn: Gpr, rm: Gpr, lsb: u32) {
        let low = self.part(size, rm);
        let value = if lsb == 0 {
            low
        } else {
            let high = self.reg(rn);
            let high = self.b.bin_n(Bin::Shl, high, size.bits().wrapping_sub(lsb));
            let low = self.b.bin_n(Bin::Shr, low, lsb);
            self.b.bin(Bin::Or, high, low)
        };
        self.set(rd, size, value);
    }

    /// 積和。
    pub(super) fn multiply_add(&mut self, op: AddSub, size: Size, rd: Gpr, ra: Gpr, x: Value, y: Value) {
        let product = self.b.bin(Bin::Mul, x, y);
        let base = self.reg(ra);
        let value = self.b.bin(
            match op {
                AddSub::Add => Bin::Add,
                AddSub::Sub => Bin::Sub,
            },
            base,
            product,
        );
        self.set(rd, size, value);
    }
}
