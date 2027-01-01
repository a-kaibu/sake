//! 一つの命令の作用。

use sake_num::{Absent, OrAbsent as _};
use sake_cpu::{Flags, Masked};
use sake_cpu::alu::{Update, low32};
use sake_isa::{Addr64, Bus, Operands};

use crate::alu::{self, Dividend};
use crate::inst::{Alu, Branch, FlagOp, LoopKind, MulDiv, Op, Place, Stack, Trap, Unary};
use crate::state::{ByteHigh, Reg, RegRef, Width};

use super::{Ctx, Done, Exit, Segment, Store, address_after, offset_of, reach, segment_base};

/// 累算器。
const ACC: RegRef = RegRef::Low(Reg::Rax);
/// 累算器の対になるレジスタ。
const DATA: RegRef = RegRef::Low(Reg::Rdx);

impl<B: Bus<Addr64>> Ctx<'_, B> {
    /// 命令 `op` の作用を写し `self.next` に書き、メモリへの書き込み (一度だけ) と命令の後の止まる理由を返す。
    pub(super) fn execute(&mut self, op: Op) -> Result<Done, Exit> {
        match op {
            Op::Alu { op, width, dst, src } => {
                let a = self.read(width, dst)?;
                let b = self.value(width, src)?;
                let (result, update) = match op {
                    Alu::Add => alu::add(width, Operands { a, b }, false),
                    Alu::Adc => alu::add(width, Operands { a, b }, self.carry()),
                    Alu::Sub | Alu::Cmp => alu::sub(width, Operands { a, b }, false),
                    Alu::Sbb => alu::sub(width, Operands { a, b }, self.carry()),
                    Alu::And => alu::logic(width, a & b),
                    Alu::Or => alu::logic(width, a | b),
                    Alu::Xor => alu::logic(width, a ^ b),
                };
                self.flags(update);
                match op {
                    Alu::Cmp => Ok(Done::NOTHING),
                    Alu::Add | Alu::Or | Alu::Adc | Alu::Sbb | Alu::And | Alu::Sub | Alu::Xor => self.put(width, dst, result),
                }
            }
            Op::Test { width, a, b } => {
                let a = self.read(width, a)?;
                let b = self.value(width, b)?;
                self.flags(alu::logic(width, a & b).1);
                Ok(Done::NOTHING)
            }
            Op::Mov { width, dst, src } => {
                let value = self.value(width, src)?;
                self.put(width, dst, value)
            }
            Op::MovExtend { signed, width, from, dst, src } => {
                let value = self.read(from, src)?;
                self.put(width, Place::Reg(RegRef::Low(dst)), if signed { from.sign_extend(value) } else { value })
            }
            Op::Lea { width, dst, mem } => self.put(width, Place::Reg(RegRef::Low(dst)), offset_of(self.old, self.next.rip, mem)),
            Op::Xchg { width, a, b } => {
                let value = self.read(width, a)?;
                self.next.set_part(width, b, value);
                self.put(width, a, self.old.part(width, b))
            }
            Op::Unary { op, width, dst } => {
                let a = self.read(width, dst)?;
                let (result, update) = match op {
                    Unary::Inc => alu::inc(width, a),
                    Unary::Dec => alu::dec(width, a),
                    Unary::Neg => alu::sub(width, Operands { a: 0, b: a }, false),
                    Unary::Not => (!a, Update::NONE),
                };
                self.flags(update);
                self.put(width, dst, result)
            }
            Op::MulDiv { op, width, src } => self.mul_div(op, width, src),
            Op::Imul { width, dst, a, b } => {
                let a = self.read(width, a)?;
                let b = b.absent_with(Absent::Omitted, || self.old.reg(dst));
                let (pair, update) = alu::imul(width, Operands { a, b });
                self.flags(update);
                self.put(width, Place::Reg(RegRef::Low(dst)), pair.low)
            }
            Op::Shift { op, width, dst, count } => {
                let a = self.read(width, dst)?;
                let (result, update) = alu::shift(op, width, a, self.count(count), self.old.flags);
                self.flags(update);
                self.put(width, dst, result)
            }
            Op::DoubleShift { left, width, dst, src, count } => {
                let a = self.read(width, dst)?;
                let (result, update) = alu::double_shift(left, width, Operands { a, b: self.old.reg(src) }, self.count(count));
                self.flags(update);
                self.put(width, dst, result)
            }
            Op::Bit { op, width, base, index } => self.bit(op, width, base, index),
            Op::BitScan { reverse, width, dst, src } => {
                let value = self.read(width, src)?;
                let (found, update) = alu::bit_scan(reverse, width, value);
                if let Some(at) = found {
                    self.next.set_part(width, RegRef::Low(dst), at);
                }
                self.flags(update);
                Ok(Done::NOTHING)
            }
            Op::Popcnt { width, dst, src } => {
                let value = self.read(width, src)?;
                let (count, update) = alu::population(width, value);
                self.flags(update);
                self.put(width, Place::Reg(RegRef::Low(dst)), count)
            }
            Op::Bswap { width, reg } => {
                let value = self.old.reg(reg).swap_bytes();
                // 32 ビットの形では、逆にした下の 4 バイトが上に来る。
                let value = if width == Width::W64 { value } else { value >> 32 };
                self.put(width, Place::Reg(RegRef::Low(reg)), value)
            }
            Op::Xadd { width, dst, src } => {
                let a = self.read(width, dst)?;
                let (sum, update) = alu::add(width, Operands { a, b: self.old.part(width, src) }, false);
                self.flags(update);
                self.next.set_part(width, src, a);
                self.put(width, dst, sum)
            }
            Op::Cmpxchg { width, dst, src } => {
                let expected = self.old.part(width, ACC);
                let found = self.read(width, dst)?;
                self.flags(alu::sub(width, Operands { a: expected, b: found }, false).1);
                if expected == found {
                    self.put(width, dst, self.old.part(width, src))
                } else {
                    self.next.set_part(width, ACC, found);
                    match dst {
                        // 読んだ値を書き戻す。レジスタの宛先は上の 32 ビットも変わらない。
                        Place::Mem(_) => self.put(width, dst, found),
                        Place::Reg(_) => Ok(Done::NOTHING),
                    }
                }
            }
            Op::CmpxchgPair { half, mem } => self.exchange_pair(half, mem),
            Op::Setcc { cond, dst } => self.put(Width::W8, dst, u64::from(cond.holds(self.old.flags))),
            Op::Cmov { cond, width, dst, src } => {
                let dst = RegRef::Low(dst);
                let value = self.read(width, src)?;
                // 条件が成り立たなくても書く: 32 ビットの形は上の 32 ビットを 0 にする。
                let value = if cond.holds(self.old.flags) { value } else { self.old.part(width, dst) };
                self.put(width, Place::Reg(dst), value)
            }
            Op::Stack(Stack::Push { width, src }) => {
                let value = self.value(width, src)?;
                Ok(Done::store(Some(self.push(width, value)?)))
            }
            Op::Stack(Stack::Pop { width, dst }) => {
                let value = self.pop(width)?;
                match dst {
                    Place::Reg(reg) => {
                        self.next.set_part(width, reg, value);
                        Ok(Done::NOTHING)
                    }
                    // メモリの宛先の番地は、RSP を進めた後の値で計算する。
                    Place::Mem(mem) => {
                        let addr = address_after(self.old, &self.next, mem, width.bytes())?;
                        Ok(Done::store(Some(Store::value(addr, width, value))))
                    }
                }
            }
            Op::Stack(Stack::Pushf { width }) => Ok(Done::store(Some(self.push(width, u64::from(self.old.flags.pushed()))?))),
            Op::Stack(Stack::Popf { width }) => {
                let value = low32(self.pop(width)?);
                let value = if width == Width::W16 { self.old.flags.word_popped(value) } else { value };
                self.next.flags = self.old.flags.popped(value);
                Ok(Done::NOTHING)
            }
            Op::Lahf => {
                self.next.set_part(Width::W8, RegRef::High(ByteHigh::Ah), u64::from((self.old.flags.bits() & Flags::LAHF) | 2));
                Ok(Done::NOTHING)
            }
            Op::Sahf => {
                let ah = low32(self.old.part(Width::W8, RegRef::High(ByteHigh::Ah)));
                self.next.flags = self.old.flags.with(Masked { mask: Flags::LAHF, value: ah });
                Ok(Done::NOTHING)
            }
            Op::Flag(op) => {
                let flags = self.old.flags;
                self.next.flags = match op {
                    FlagOp::Clc => flags.with(Masked { mask: Flags::CF, value: 0 }),
                    FlagOp::Stc => flags.with(Masked { mask: Flags::CF, value: Flags::CF }),
                    FlagOp::Cmc => flags.with(Masked { mask: Flags::CF, value: !flags.bits() }),
                    FlagOp::Cld => flags.with(Masked { mask: Flags::DF, value: 0 }),
                    FlagOp::Std => flags.with(Masked { mask: Flags::DF, value: Flags::DF }),
                };
                Ok(Done::NOTHING)
            }
            Op::Extend { width } => {
                let half = match width {
                    Width::W8 | Width::W16 => Width::W8,
                    Width::W32 => Width::W16,
                    Width::W64 => Width::W32,
                };
                self.put(width, Place::Reg(ACC), half.sign_extend(self.old.reg(Reg::Rax)))
            }
            Op::SignSplit { width } => {
                let negative = self.old.reg(Reg::Rax) & width.sign() != 0;
                self.put(width, Place::Reg(DATA), if negative { u64::MAX } else { 0 })
            }
            Op::Xlat { seg, addr } => {
                let al = self.old.part(Width::W8, ACC);
                let offset = self.old.reg(Reg::Rbx).wrapping_add(al) & addr.width().mask();
                let addr = reach(segment_base(self.old, seg).wrapping_add(offset), 1, Segment::Data)?;
                let value = self.load(Width::W8, addr)?;
                self.put(Width::W8, Place::Reg(ACC), value)
            }
            Op::Branch(Branch::Call { target }) => {
                let target = self.target(target)?;
                let back = self.next.rip;
                let store = Some(self.push(Width::W64, back)?);
                // 正準でない分岐先の例外は、戻る番地を積んだ後に起きる。
                Ok(Done { store, after: self.jump(target).err() })
            }
            Op::Branch(Branch::Jmp { target }) => {
                let target = self.target(target)?;
                self.jump(target)?;
                Ok(Done::NOTHING)
            }
            Op::Branch(Branch::Jcc { cond, target }) => {
                if cond.holds(self.old.flags) {
                    self.jump(target)?;
                }
                Ok(Done::NOTHING)
            }
            Op::Branch(Branch::Loop { kind, target, addr }) => {
                let (counter, width) = (RegRef::Low(Reg::Rcx), addr.width());
                let zero = self.old.flags.any(Flags::ZF);
                let taken = match kind {
                    LoopKind::Jecxz => self.old.part(width, counter) == 0,
                    LoopKind::Loop | LoopKind::Loope | LoopKind::Loopne => {
                        self.next.set_part(width, counter, self.old.reg(Reg::Rcx).wrapping_sub(1));
                        self.next.part(width, counter) != 0
                            && match kind {
                                LoopKind::Loope => zero,
                                LoopKind::Loopne => !zero,
                                LoopKind::Loop | LoopKind::Jecxz => true,
                            }
                    }
                };
                if taken {
                    self.jump(target)?;
                }
                Ok(Done::NOTHING)
            }
            Op::Branch(Branch::Ret { pop }) => {
                let target = self.pop(Width::W64)?;
                self.jump(target)?;
                self.next.set_reg(Reg::Rsp, self.next.reg(Reg::Rsp).wrapping_add(u64::from(pop)));
                Ok(Done::NOTHING)
            }
            Op::Stack(Stack::Leave { width }) => {
                self.next.set_reg(Reg::Rsp, self.old.reg(Reg::Rbp));
                let rbp = self.pop(width)?;
                self.put(width, Place::Reg(RegRef::Low(Reg::Rbp)), rbp)
            }
            Op::Stack(Stack::Enter { width, size, level }) => self.enter(width, size, level),
            Op::Stack(Stack::PushSelector { width, src }) => self.push_selector(width, src),
            Op::Stack(Stack::PopSelector { width, dst }) => self.pop_selector(width, dst),
            Op::Selector(op) => self.selector(op),
            Op::Str { op, width, rep, seg, addr } => self.string(op, width, rep, seg, addr),
            Op::Nop => Ok(Done::NOTHING),
            Op::Sse(op) => self.sse(op),
            Op::X87 { op, mem } => self.x87(op, mem),
            Op::Mmx { op, mem, other } => self.mmx(op, mem, other),
            Op::Cpuid => {
                let table = super::cpuid::leaf(low32(self.old.reg(Reg::Rax)));
                for (reg, value) in [Reg::Rax, Reg::Rbx, Reg::Rcx, Reg::Rdx].into_iter().zip(table) {
                    self.next.set_reg(reg, u64::from(value));
                }
                Ok(Done::NOTHING)
            }
            Op::Rdtsc => Err(Exit::TimeStamp),
            Op::Syscall => {
                self.next.set_reg(Reg::Rcx, self.next.rip);
                self.next.set_reg(Reg::R11, u64::from(self.old.flags.pushed()));
                Ok(Done::after(Exit::Syscall))
            }
            Op::Trap(trap) => match trap {
                Trap::Breakpoint | Trap::Interrupt(_) | Trap::SingleStep => Ok(Done::after(Exit::Trap(trap))),
                Trap::DivideError(_) | Trap::InvalidOpcode | Trap::Privileged | Trap::TooLong | Trap::Protection | Trap::Stack | Trap::SimdError(_) | Trap::FloatError(_) => Err(Exit::Trap(trap)),
            },
        }
    }

    /// 累算器との掛け算・割り算。8 ビットの形の上の半分は AH、他は DX・EDX・RDX。
    fn mul_div(&mut self, op: MulDiv, width: Width, src: Place) -> Result<Done, Exit> {
        let value = self.read(width, src)?;
        let high = if width == Width::W8 { RegRef::High(ByteHigh::Ah) } else { DATA };
        let (a, d) = (self.old.part(width, ACC), self.old.part(width, high));
        let answer = match op {
            MulDiv::Mul => Ok(alu::mul(width, Operands { a, b: value })),
            MulDiv::Imul => Ok(alu::imul(width, Operands { a, b: value })),
            MulDiv::Div => alu::div(width, Dividend { low: a, high: d, divisor: value }),
            MulDiv::Idiv => alu::idiv(width, Dividend { low: a, high: d, divisor: value }),
        };
        let (pair, update) = answer.map_err(|error| Exit::Trap(Trap::DivideError(error)))?;
        self.next.set_part(width, ACC, pair.low);
        self.next.set_part(width, high, pair.high);
        self.flags(update);
        Ok(Done::NOTHING)
    }
}
