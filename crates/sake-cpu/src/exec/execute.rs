//! 一つの命令の作用。

use crate::alu::{self, Update};
use crate::inst::{Alu, FlagOp, LoopKind, MulDiv, Op, Place, Trap, Unary};
use crate::state::{Flags, Reg, RegRef, Width};

use super::{Bus, Ctx, Done, Exit, Store, address_of, offset_of, segment_base};

impl<B: Bus> Ctx<'_, B> {

    /// # 契約
    /// - 前: `self.next` は命令の前の状態の写しで、EIP は次の命令 @caller
    /// - 拒む: メモリを読めなければ `Fault`、扱わない形は `Unsupported`、命令の先頭を指す例外 (割り算の誤り、特権命令など) は `Trap`
    /// - 後: 命令 `op` の作用を写し `self.next` (x87 なら `self.fpu`) に書き、メモリへの書き込み (一度だけ) と命令の後のトラップを返す
    /// - 変える: self
    /// - 失敗: 変えうる self — 写しの上の途中の変更と、Bus が控えた失敗の理由。step は失敗した命令の写しを捨てる
    pub(super) fn execute(&mut self, op: Op) -> Result<Done, Exit> {
        Ok(match op {
            Op::Alu { op, width, dst, src } => {
                let a = self.read(width, dst)?;
                let b = self.value(width, src)?;
                let (result, update) = match op {
                    Alu::Add => alu::add(width, a, b, false),
                    Alu::Adc => alu::add(width, a, b, self.carry()),
                    Alu::Sub | Alu::Cmp => alu::sub(width, a, b, false),
                    Alu::Sbb => alu::sub(width, a, b, self.carry()),
                    Alu::And => alu::logic(width, a & b),
                    Alu::Or => alu::logic(width, a | b),
                    Alu::Xor => alu::logic(width, a ^ b),
                };
                self.flags(update);
                match op {
                    Alu::Cmp => Done::NOTHING,
                    Alu::Add | Alu::Or | Alu::Adc | Alu::Sbb | Alu::And | Alu::Sub | Alu::Xor => {
                        Done::store(self.write(width, dst, result))
                    }
                }
            }
            Op::Test { width, a, b } => {
                let a = self.read(width, a)?;
                let b = self.value(width, b)?;
                let (_, update) = alu::logic(width, a & b);
                self.flags(update);
                Done::NOTHING
            }
            Op::Mov { width, dst, src } => {
                let value = self.value(width, src)?;
                Done::store(self.write(width, dst, value))
            }
            Op::MovExtend { signed, width: _, from, dst, src } => {
                let value = self.read(from, src)?;
                self.next.set_part(dst, if signed { from.sign_extend(value) } else { value });
                Done::NOTHING
            }
            Op::Lea { dst, mem } => {
                self.next.set_part(dst, offset_of(self.old, mem));
                Done::NOTHING
            }
            Op::Xchg { width, a, b } => {
                let value = self.read(width, a)?;
                let other = self.old.part(b);
                self.next.set_part(b, value);
                Done::store(self.write(width, a, other))
            }
            Op::Unary { op, width, dst } => {
                let a = self.read(width, dst)?;
                let (result, update) = match op {
                    Unary::Inc => alu::inc(width, a),
                    Unary::Dec => alu::dec(width, a),
                    Unary::Neg => alu::neg(width, a),
                    Unary::Not => (!a & width.mask(), Update::NONE),
                };
                self.flags(update);
                Done::store(self.write(width, dst, result))
            }
            Op::MulDiv { op, width, src } => {
                let value = self.read(width, src)?;
                let (low, high) = (RegRef::accumulator(width), RegRef::accumulator_high(width));
                let (a, d) = (self.old.part(low), self.old.part(high));
                let (pair, update) = match op {
                    MulDiv::Mul => alu::mul(width, a, value),
                    MulDiv::Imul => alu::imul(width, a, value),
                    MulDiv::Div => alu::div(width, a, d, value).map_err(|error| Exit::Trap(Trap::DivideError(error)))?,
                    MulDiv::Idiv => alu::idiv(width, a, d, value).map_err(|error| Exit::Trap(Trap::DivideError(error)))?,
                };
                self.next.set_part(low, pair.low);
                self.next.set_part(high, pair.high);
                self.flags(update);
                Done::NOTHING
            }
            Op::Imul { width, dst, a, b } => {
                let a = self.read(width, a)?;
                let b = b.unwrap_or_else(|| self.old.part(dst));
                let (result, update) = alu::imul_truncating(width, a, b);
                self.next.set_part(dst, result);
                self.flags(update);
                Done::NOTHING
            }
            Op::Shift { op, width, dst, count } => {
                let a = self.read(width, dst)?;
                let (result, update) = alu::shift(op, width, a, self.count(count), self.old.flags);
                self.flags(update);
                Done::store(self.write(width, dst, result))
            }
            Op::DoubleShift { left, width, dst, src, count } => {
                let a = self.read(width, dst)?;
                let (result, update) = alu::double_shift(left, width, a, self.old.part(src), self.count(count));
                self.flags(update);
                Done::store(self.write(width, dst, result))
            }
            Op::Bit { op, width, base, index } => self.bit(op, width, base, index)?,
            Op::BitScan { reverse, width, dst, src } => {
                let value = self.read(width, src)?;
                let (found, update) = alu::bit_scan(reverse, width, value);
                if let Some(at) = found {
                    self.next.set_part(dst, at);
                }
                self.flags(update);
                Done::NOTHING
            }
            Op::Bswap { reg } => {
                self.next.set_reg(reg, self.old.reg(reg).swap_bytes());
                Done::NOTHING
            }
            Op::Xadd { width, dst, src } => {
                let a = self.read(width, dst)?;
                let (sum, update) = alu::add(width, a, self.old.part(src), false);
                self.flags(update);
                self.next.set_part(src, a);
                Done::store(self.write(width, dst, sum))
            }
            Op::Cmpxchg { width, dst, src } => {
                let acc = RegRef::accumulator(width);
                let expected = self.old.part(acc);
                let found = self.read(width, dst)?;
                let (_, update) = alu::sub(width, expected, found, false);
                self.flags(update);
                if expected == found {
                    Done::store(self.write(width, dst, self.old.part(src)))
                } else {
                    self.next.set_part(acc, found);
                    Done::store(self.write(width, dst, found))
                }
            }
            Op::Cmpxchg8b { mem } => {
                let addr = address_of(self.old, mem);
                let found = u64::from_le_bytes(self.load_array::<8>(addr)?);
                let pair = |high: Reg, low: Reg| u64::from(self.old.reg(high)) << 32 | u64::from(self.old.reg(low));
                let equal = pair(Reg::Edx, Reg::Eax) == found;
                let written = if equal { pair(Reg::Ecx, Reg::Ebx) } else { found };
                if !equal {
                    let [a, b, c, d, e, f, g, h] = found.to_le_bytes();
                    self.next.set_reg(Reg::Eax, u32::from_le_bytes([a, b, c, d]));
                    self.next.set_reg(Reg::Edx, u32::from_le_bytes([e, f, g, h]));
                }
                self.next.flags = self.old.flags.with(Flags::ZF, if equal { Flags::ZF } else { 0 });
                Done::store(Some(Store::bytes(addr, &written.to_le_bytes())))
            }
            Op::Setcc { cond, dst } => {
                let value = u32::from(cond.holds(self.old.flags));
                Done::store(self.write(Width::W8, dst, value))
            }
            Op::Cmov { cond, width, dst, src } => {
                let value = self.read(width, src)?;
                if cond.holds(self.old.flags) {
                    self.next.set_part(dst, value);
                }
                Done::NOTHING
            }
            Op::Push { src } => {
                let value = self.value(Width::W32, src)?;
                Done::store(Some(self.push(value)))
            }
            Op::Pop { dst } => {
                let value = self.pop()?;
                match dst {
                    Place::Reg(reg) => {
                        self.next.set_part(reg, value);
                        Done::NOTHING
                    }
                    // メモリの宛先のアドレスは、ESP を進めた後の値で計算する。
                    Place::Mem(mem) => {
                        Done::store(Some(Store::value(address_of(&self.next, mem), Width::W32, value)))
                    }
                }
            }
            Op::Pushad => {
                let esp = self.old.reg(Reg::Esp).wrapping_sub(32);
                let mut bytes = [0; 32];
                let order = [Reg::Edi, Reg::Esi, Reg::Ebp, Reg::Esp, Reg::Ebx, Reg::Edx, Reg::Ecx, Reg::Eax];
                for (chunk, reg) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(order) {
                    *chunk = self.old.reg(reg).to_le_bytes();
                }
                self.next.set_reg(Reg::Esp, esp);
                Done::store(Some(Store { addr: esp, bytes, len: 32, mask: u32::MAX }))
            }
            Op::Popad => {
                let esp = self.old.reg(Reg::Esp);
                let mut bytes = [0; 32];
                self.bus.load(esp, &mut bytes).map_err(Exit::Fault)?;
                let order = [Reg::Edi, Reg::Esi, Reg::Ebp, Reg::Esp, Reg::Ebx, Reg::Edx, Reg::Ecx, Reg::Eax];
                for (chunk, reg) in bytes.as_chunks::<4>().0.iter().zip(order) {
                    self.next.set_reg(reg, u32::from_le_bytes(*chunk));
                }
                // 積んであった ESP は捨てる。
                self.next.set_reg(Reg::Esp, esp.wrapping_add(32));
                Done::NOTHING
            }
            Op::Pushf { narrow: false } => Done::store(Some(self.push(self.old.flags.pushed()))),
            Op::Pushf { narrow: true } => Done::store(Some(self.push_word(self.old.flags.pushed()))),
            Op::Popf { narrow } => {
                let value = if narrow { self.old.flags.word_popped(self.pop_word()?) } else { self.pop()? };
                self.next.flags = self.old.flags.popped(value);
                Done::NOTHING
            }
            Op::Lahf => {
                let low = (self.old.flags.bits() & Flags::LAHF) | 2;
                self.next.set_part(RegRef::AH, low);
                Done::NOTHING
            }
            Op::Sahf => {
                let ah = self.old.part(RegRef::AH);
                self.next.flags = self.old.flags.with(Flags::LAHF, ah);
                Done::NOTHING
            }
            Op::Flag(op) => {
                let flags = self.old.flags;
                self.next.flags = match op {
                    FlagOp::Clc => flags.with(Flags::CF, 0),
                    FlagOp::Stc => flags.with(Flags::CF, Flags::CF),
                    FlagOp::Cmc => flags.with(Flags::CF, !flags.bits()),
                    FlagOp::Cld => flags.with(Flags::DF, 0),
                    FlagOp::Std => flags.with(Flags::DF, Flags::DF),
                };
                Done::NOTHING
            }
            Op::Extend { narrow } => {
                let (from, to) = if narrow { (Width::W8, Width::W16) } else { (Width::W16, Width::W32) };
                let value = from.sign_extend(self.old.part(RegRef::accumulator(from)));
                self.next.set_part(RegRef::accumulator(to), value);
                Done::NOTHING
            }
            Op::SignSplit { narrow } => {
                let width = if narrow { Width::W16 } else { Width::W32 };
                let negative = self.old.part(RegRef::accumulator(width)) & width.sign() != 0;
                self.next.set_part(RegRef::accumulator_high(width), if negative { width.mask() } else { 0 });
                Done::NOTHING
            }
            Op::Xlat { seg, addr } => {
                let al = RegRef::accumulator(Width::W8);
                let offset = self.old.reg(Reg::Ebx).wrapping_add(self.old.part(al)) & addr.mask();
                let address = segment_base(self.old, seg).wrapping_add(offset);
                let value = self.load(Width::W8, address)?;
                self.next.set_part(al, value);
                Done::NOTHING
            }
            Op::Call { target } => {
                let target = self.target(target)?;
                let back = self.next.eip;
                let store = self.push(back);
                self.next.eip = target;
                Done::store(Some(store))
            }
            Op::Jmp { target } => {
                self.next.eip = self.target(target)?;
                Done::NOTHING
            }
            Op::Jcc { cond, target } => {
                if cond.holds(self.old.flags) {
                    self.next.eip = target;
                }
                Done::NOTHING
            }
            Op::Loop { kind, target, addr } => {
                let zero = self.old.flags.any(Flags::ZF);
                let counter = addr.reg(Reg::Ecx);
                let taken = match kind {
                    LoopKind::Jecxz => self.old.part(counter) == 0,
                    LoopKind::Loop | LoopKind::Loope | LoopKind::Loopne => {
                        let ecx = self.old.part(counter).wrapping_sub(1) & addr.mask();
                        self.next.set_part(counter, ecx);
                        ecx != 0
                            && match kind {
                                LoopKind::Loope => zero,
                                LoopKind::Loopne => !zero,
                                LoopKind::Loop | LoopKind::Jecxz => true,
                            }
                    }
                };
                if taken {
                    self.next.eip = target;
                }
                Done::NOTHING
            }
            Op::Ret { pop } => {
                self.next.eip = self.pop()?;
                let esp = self.next.reg(Reg::Esp).wrapping_add(u32::from(pop));
                self.next.set_reg(Reg::Esp, esp);
                Done::NOTHING
            }
            Op::Leave => {
                self.next.set_reg(Reg::Esp, self.old.reg(Reg::Ebp));
                let ebp = self.pop()?;
                self.next.set_reg(Reg::Ebp, ebp);
                Done::NOTHING
            }
            Op::Str { op, width, rep, seg, addr } => self.string(op, width, rep, seg, addr)?,
            Op::Nop => Done::NOTHING,
            Op::Cpuid => {
                let [eax, ebx, ecx, edx] = super::cpuid::leaf(self.old.reg(Reg::Eax));
                for (reg, value) in [(Reg::Eax, eax), (Reg::Ebx, ebx), (Reg::Ecx, ecx), (Reg::Edx, edx)] {
                    self.next.set_reg(reg, value);
                }
                Done::NOTHING
            }
            Op::Rdtsc => return Err(Exit::TimeStamp),
            Op::Trap(trap) => match trap {
                Trap::DivideError(_) | Trap::InvalidOpcode | Trap::Privileged | Trap::TooLong | Trap::FloatError(_) | Trap::SimdError(_) | Trap::Protection => return Err(Exit::Trap(trap)),
                Trap::Breakpoint | Trap::Overflow | Trap::Interrupt(_) | Trap::SingleStep => {
                    Done { store: None, saved: None, after: Some(trap), fault: None }
                }
            },
            Op::Into => {
                let after = if self.old.flags.any(Flags::OF) { Some(Trap::Overflow) } else { None };
                Done { store: None, saved: None, after, fault: None }
            }
            Op::X87(op) => self.x87(op)?,
            Op::Sse(op) => self.sse(op)?,
            Op::Mmx(op) => self.mmx(op)?,
        })
    }
}
