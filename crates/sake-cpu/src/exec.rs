//! 参照実行器: 命令を一つずつ、明示的なメモリアクセス ([`Bus`]) を通して実行する。
//!
//! # 契約
//!
//! - 一つの命令 (文字列命令では一回の繰り返し) は、完了するか、状態を何も変えないかの
//!   どちらかである。fault を返したとき、CPU の状態とメモリは命令の前のままである。
//! - 一つの命令がメモリへ書くのは一度だけで、他の全ての読み出しと計算の後である。
//!   実行の本体 ([`Ctx`]) は読み出ししかできず、書き込みは値 ([`Store`]) として返す。
//! - 実行量の単位は命令一つ (文字列命令では繰り返し一回)。翻訳の区切りや最適化で変わらない。

use crate::alu::{self, Update};
use crate::decode::{DecodeError, MAX_LEN, decode};
use crate::inst::{
    Alu, BitIndex, BitOp, Count, FlagOp, LoopKind, MemRef, MulDiv, Op, Place, Rep, Seg, StrOp, Target, Trap, Unary,
    Value,
};
use crate::state::{Cpu, Flags, Part, Reg, RegRef, Width};

/// メモリへのアクセスの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// 読み出し。
    Read,
    /// 書き込み。
    Write,
    /// 命令としての読み出し。
    Execute,
}

/// アクセスが失敗した理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// アドレスに内容が無い。
    NotPresent,
    /// 権限が無い。
    Protection,
}

/// メモリアクセスの失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemFault {
    /// 失敗した最初のアドレス。
    pub addr: u32,
    /// アクセスの種類。
    pub access: Access,
    /// 理由。
    pub cause: Cause,
}

/// ゲストのメモリへの明示的なアクセス。
///
/// どの操作も、範囲の全部が成功するか、何も変えずに失敗するかのどちらかでなければならない。
/// 範囲がアドレス空間の終わりをまたぐアクセスは失敗として返す。
pub trait Bus {
    /// `addr` から `out` の長さだけ読む。
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault>;
    /// `addr` から `out` の長さだけ、命令として読む。
    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault>;
    /// `addr` から `data` を書く。
    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault>;
}

/// 実行器が扱わない命令に当たったときの記録。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unsupported {
    /// 命令のアドレス。
    pub eip: u32,
    /// 命令の先頭から読めたバイト列。
    pub bytes: [u8; 15],
    /// `bytes` のうち読めた数。
    pub len: u8,
}

/// 実行が止まった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// 実行量を使い切った。
    Budget,
    /// EIP が境界の範囲 ([`Gate`]) に入った。値はそのアドレス。
    Gate(u32),
    /// メモリアクセスが失敗した。状態は命令の前のままである。
    Fault(MemFault),
    /// CPU の例外、またはソフトウェア割り込み。
    Trap(Trap),
    /// この実行器が扱わない命令。ゲストの誤りではない。状態は命令の前のままである。
    Unsupported(Unsupported),
}

/// 実行器から外 (API の呼び出し、スレッドの終わり) へ出る境界のアドレス範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gate {
    /// 最初のアドレス。
    pub first: u32,
    /// 最後のアドレス。
    pub last: u32,
}

impl Gate {
    /// `addr` が範囲の中か。
    #[must_use]
    pub const fn contains(self, addr: u32) -> bool {
        self.first <= addr && addr <= self.last
    }
}

/// [`run`] の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ran {
    /// 止まった理由。
    pub exit: Exit,
    /// 完了した命令の数。
    pub steps: u64,
}

/// 完了した一つの命令についての情報。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stepped {
    /// この命令が書いたフラグのうち、仕様が値を定めていないビット。
    pub undefined: u32,
}

/// 一つの命令がメモリへ行う、ただ一度の書き込み。
#[derive(Clone, Copy, Debug)]
struct Store {
    addr: u32,
    bytes: [u8; 32],
    len: u8,
}

impl Store {
    fn value(addr: u32, width: Width, value: u32) -> Store {
        let mut bytes = [0; 32];
        let [b0, b1, b2, b3] = value.to_le_bytes();
        bytes[0] = b0;
        bytes[1] = b1;
        bytes[2] = b2;
        bytes[3] = b3;
        let len = match width {
            Width::W8 => 1,
            Width::W16 => 2,
            Width::W32 => 4,
        };
        Store { addr, bytes, len }
    }
}

/// 命令の後に起こすトラップと、書き込み。
struct Done {
    store: Option<Store>,
    after: Option<Trap>,
}

impl Done {
    const NOTHING: Done = Done { store: None, after: None };

    const fn store(store: Option<Store>) -> Done {
        Done { store, after: None }
    }
}

/// 一つの命令の実行の文脈。`old` は命令の前の状態、`next` は命令の後の状態になる写し。
struct Ctx<'a, B> {
    old: &'a Cpu,
    next: Cpu,
    bus: &'a mut B,
    undefined: u32,
}

const fn accumulator(width: Width) -> RegRef {
    RegRef::low(width, Reg::Eax)
}

/// 掛け算・割り算の上位の半分が入る場所 (AH・DX・EDX)。
const fn accumulator_high(width: Width) -> RegRef {
    match width {
        Width::W8 => RegRef { reg: Reg::Eax, part: Part::High8 },
        Width::W16 | Width::W32 => RegRef::low(width, Reg::Edx),
    }
}

/// セグメントの基底を足す前の実効アドレス。
fn offset_of(cpu: &Cpu, mem: MemRef) -> u32 {
    let base = mem.base.map_or(0, |reg| cpu.reg(reg));
    let index = mem.index.map_or(0, |(reg, scale)| cpu.reg(reg) << (scale & 3));
    base.wrapping_add(index).wrapping_add(mem.disp)
}

fn segment_base(cpu: &Cpu, seg: Seg) -> u32 {
    match seg {
        Seg::Flat => 0,
        Seg::Fs => cpu.fs_base,
        Seg::Gs => cpu.gs_base,
    }
}

fn address_of(cpu: &Cpu, mem: MemRef) -> u32 {
    segment_base(cpu, mem.seg).wrapping_add(offset_of(cpu, mem))
}

impl<B: Bus> Ctx<'_, B> {
    fn load(&mut self, width: Width, addr: u32) -> Result<u32, Exit> {
        let mut bytes = [0; 4];
        let out = match width {
            Width::W8 => &mut bytes[..1],
            Width::W16 => &mut bytes[..2],
            Width::W32 => &mut bytes[..],
        };
        self.bus.load(addr, out).map_err(Exit::Fault)?;
        Ok(u32::from_le_bytes(bytes))
    }

    fn read(&mut self, width: Width, place: Place) -> Result<u32, Exit> {
        match place {
            Place::Reg(reg) => Ok(self.old.part(reg)),
            Place::Mem(mem) => self.load(width, address_of(self.old, mem)),
        }
    }

    fn value(&mut self, width: Width, value: Value) -> Result<u32, Exit> {
        match value {
            Value::Place(place) => self.read(width, place),
            Value::Imm(imm) => Ok(imm),
        }
    }

    /// 場所へ書く。レジスタなら `next` を変え、メモリなら書き込みを返す。
    fn write(&mut self, width: Width, place: Place, value: u32) -> Option<Store> {
        match place {
            Place::Reg(reg) => {
                self.next.set_part(reg, value);
                None
            }
            Place::Mem(mem) => Some(Store::value(address_of(self.old, mem), width, value)),
        }
    }

    fn flags(&mut self, update: Update) {
        self.next.flags = update.apply(self.next.flags);
        self.undefined |= update.undefined();
    }

    fn carry(&self) -> bool {
        self.old.flags.any(Flags::CF)
    }

    /// スタックへ積む書き込みを作り、ESP を進める。
    fn push(&mut self, value: u32) -> Store {
        let esp = self.next.reg(Reg::Esp).wrapping_sub(4);
        self.next.set_reg(Reg::Esp, esp);
        Store::value(esp, Width::W32, value)
    }

    /// スタックから下ろし、ESP を進める。
    fn pop(&mut self) -> Result<u32, Exit> {
        let esp = self.next.reg(Reg::Esp);
        let value = self.load(Width::W32, esp)?;
        self.next.set_reg(Reg::Esp, esp.wrapping_add(4));
        Ok(value)
    }

    fn count(&self, count: Count) -> u32 {
        match count {
            Count::Imm(imm) => u32::from(imm),
            Count::Cl => self.old.reg(Reg::Ecx) & 0xFF,
        }
    }

    fn target(&mut self, target: Target) -> Result<u32, Exit> {
        match target {
            Target::Direct(addr) => Ok(addr),
            Target::Indirect(place) => self.read(Width::W32, place),
        }
    }

    fn execute(&mut self, op: Op) -> Result<Done, Exit> {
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
                let (low, high) = (accumulator(width), accumulator_high(width));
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
                let acc = accumulator(width);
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
                Done::store(Some(Store { addr: esp, bytes, len: 32 }))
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
            Op::Pushfd => Done::store(Some(self.push(self.old.flags.pushed()))),
            Op::Popfd => {
                let value = self.pop()?;
                self.next.flags = self.old.flags.popped(value);
                Done::NOTHING
            }
            Op::Lahf => {
                let low = (self.old.flags.bits() & LAHF) | 2;
                self.next.set_part(RegRef { reg: Reg::Eax, part: Part::High8 }, low);
                Done::NOTHING
            }
            Op::Sahf => {
                let ah = self.old.part(RegRef { reg: Reg::Eax, part: Part::High8 });
                self.next.flags = self.old.flags.with(LAHF, ah);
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
                let value = from.sign_extend(self.old.part(accumulator(from)));
                self.next.set_part(accumulator(to), value);
                Done::NOTHING
            }
            Op::SignSplit { narrow } => {
                let width = if narrow { Width::W16 } else { Width::W32 };
                let negative = self.old.part(accumulator(width)) & width.sign() != 0;
                self.next.set_part(accumulator_high(width), if negative { width.mask() } else { 0 });
                Done::NOTHING
            }
            Op::Xlat { seg } => {
                let al = accumulator(Width::W8);
                let offset = self.old.reg(Reg::Ebx).wrapping_add(self.old.part(al));
                let value = self.load(Width::W8, segment_base(self.old, seg).wrapping_add(offset))?;
                self.next.set_part(al, value);
                Done::NOTHING
            }
            Op::Call { target } => {
                let target = self.target(target)?;
                let store = self.push(self.next.eip);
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
            Op::Loop { kind, target } => {
                let zero = self.old.flags.any(Flags::ZF);
                let taken = match kind {
                    LoopKind::Jecxz => self.old.reg(Reg::Ecx) == 0,
                    LoopKind::Loop | LoopKind::Loope | LoopKind::Loopne => {
                        let ecx = self.old.reg(Reg::Ecx).wrapping_sub(1);
                        self.next.set_reg(Reg::Ecx, ecx);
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
            Op::Str { op, width, rep, seg } => self.string(op, width, rep, seg)?,
            Op::Nop => Done::NOTHING,
            Op::Trap(trap) => match trap {
                Trap::DivideError(_) | Trap::InvalidOpcode | Trap::Privileged | Trap::TooLong => return Err(Exit::Trap(trap)),
                Trap::Breakpoint | Trap::Overflow | Trap::Interrupt(_) | Trap::SingleStep => {
                    Done { store: None, after: Some(trap) }
                }
            },
            Op::Into => {
                let after = if self.old.flags.any(Flags::OF) { Some(Trap::Overflow) } else { None };
                Done { store: None, after }
            }
        })
    }

    fn bit(&mut self, op: BitOp, width: Width, base: Place, index: BitIndex) -> Result<Done, Exit> {
        let bits = width.bits();
        let (bit, base) = match (index, base) {
            (BitIndex::Imm(imm), base) => (u32::from(imm) % bits, base),
            (BitIndex::Reg(reg), Place::Reg(_)) => (self.old.part(reg) % bits, base),
            // メモリが相手なら、符号つきのビット番号が指す語まで進む。
            (BitIndex::Reg(reg), Place::Mem(mem)) => {
                let index = width.sign_extend(self.old.part(reg));
                let words = index.cast_signed() >> bits.trailing_zeros();
                let step = words.wrapping_mul(width.bytes().cast_signed()).cast_unsigned();
                (index % bits, Place::Mem(MemRef { disp: mem.disp.wrapping_add(step), ..mem }))
            }
        };
        let value = self.read(width, base)?;
        let mask = 1u32 << bit;
        self.flags(alu::bit_test(value & mask != 0));
        Ok(match op {
            BitOp::Test => Done::NOTHING,
            BitOp::Set => Done::store(self.write(width, base, value | mask)),
            BitOp::Reset => Done::store(self.write(width, base, value & !mask)),
            BitOp::Complement => Done::store(self.write(width, base, value ^ mask)),
        })
    }

    /// 文字列命令の一回ぶん。繰り返しが残っていれば EIP を命令の先頭へ戻す。
    fn string(&mut self, op: StrOp, width: Width, rep: Rep, seg: Seg) -> Result<Done, Exit> {
        let repeated = rep != Rep::None;
        if repeated && self.old.reg(Reg::Ecx) == 0 {
            return Ok(Done::NOTHING);
        }
        let step = if self.old.flags.any(Flags::DF) { width.bytes().wrapping_neg() } else { width.bytes() };
        let (esi, edi) = (self.old.reg(Reg::Esi), self.old.reg(Reg::Edi));
        let source = segment_base(self.old, seg).wrapping_add(esi);
        let acc = accumulator(width);
        let (uses_esi, uses_edi) = match op {
            StrOp::Movs | StrOp::Cmps => (true, true),
            StrOp::Stos | StrOp::Scas => (false, true),
            StrOp::Lods => (true, false),
        };
        let store = match op {
            StrOp::Movs => Some(Store::value(edi, width, self.load(width, source)?)),
            StrOp::Stos => Some(Store::value(edi, width, self.old.part(acc))),
            StrOp::Lods => {
                let value = self.load(width, source)?;
                self.next.set_part(acc, value);
                None
            }
            StrOp::Cmps => {
                let a = self.load(width, source)?;
                let b = self.load(width, edi)?;
                self.flags(alu::sub(width, a, b, false).1);
                None
            }
            StrOp::Scas => {
                let b = self.load(width, edi)?;
                self.flags(alu::sub(width, self.old.part(acc), b, false).1);
                None
            }
        };
        if uses_esi {
            self.next.set_reg(Reg::Esi, esi.wrapping_add(step));
        }
        if uses_edi {
            self.next.set_reg(Reg::Edi, edi.wrapping_add(step));
        }
        if repeated {
            let ecx = self.old.reg(Reg::Ecx).wrapping_sub(1);
            self.next.set_reg(Reg::Ecx, ecx);
            let zero = self.next.flags.any(Flags::ZF);
            let matches = match (op, rep) {
                (StrOp::Cmps | StrOp::Scas, Rep::Rep) => zero,
                (StrOp::Cmps | StrOp::Scas, Rep::Repne) => !zero,
                (StrOp::Cmps | StrOp::Scas, Rep::None) | (StrOp::Movs | StrOp::Stos | StrOp::Lods, _) => true,
            };
            if ecx != 0 && matches {
                self.next.eip = self.old.eip;
            }
        }
        Ok(Done::store(store))
    }
}

/// LAHF・SAHF が扱うフラグ (SF・ZF・AF・PF・CF)。
const LAHF: u32 = Flags::SF | Flags::ZF | Flags::AF | Flags::PF | Flags::CF;

/// EIP の命令を、読める範囲で読む。読めた数と、途中で失敗したならその失敗を返す。
fn fetch<B: Bus>(bus: &mut B, eip: u32) -> ([u8; 15], u8, Option<MemFault>) {
    let mut bytes = [0; 15];
    if bus.fetch(eip, &mut bytes).is_ok() {
        return (bytes, MAX_LEN, None);
    }
    // 命令が読める範囲の終わり近くにある。一バイトずつ、読めるところまで読む。
    let mut len = 0;
    let mut addr = eip;
    for byte in &mut bytes {
        if let Err(fault) = bus.fetch(addr, core::slice::from_mut(byte)) {
            return (bytes, len, Some(fault));
        }
        len += 1;
        addr = addr.wrapping_add(1);
    }
    (bytes, len, None)
}

/// 命令を一つ実行する。
///
/// 失敗のうち [`Exit::Fault`]・[`Exit::Unsupported`] と、命令の先頭を指す例外
/// (`DivideError`・`InvalidOpcode`・`Privileged`・`TooLong`) では、状態は変わらない。
/// それ以外のトラップでは、命令は完了している。
pub fn step<B: Bus>(cpu: &mut Cpu, bus: &mut B) -> Result<Stepped, Exit> {
    let eip = cpu.eip;
    let (bytes, len, fault) = fetch(bus, eip);
    let inst = match decode(bytes.get(..usize::from(len)).unwrap_or(&bytes), eip) {
        Ok(inst) => inst,
        Err(DecodeError::Short) => {
            // 15 バイト読めていれば `Short` にはならない。読めなかった理由が必ずある。
            return Err(fault.map_or(Exit::Trap(Trap::TooLong), Exit::Fault));
        }
        Err(DecodeError::Unsupported) => return Err(Exit::Unsupported(Unsupported { eip, bytes, len })),
        Err(DecodeError::Invalid) => return Err(Exit::Trap(Trap::InvalidOpcode)),
        Err(DecodeError::TooLong) => return Err(Exit::Trap(Trap::TooLong)),
    };
    let single_step = cpu.flags.any(Flags::TF);
    let mut next = *cpu;
    next.eip = eip.wrapping_add(u32::from(inst.len));
    let mut ctx = Ctx { old: cpu, next, bus, undefined: 0 };
    let done = ctx.execute(inst.op)?;
    let (next, undefined) = (ctx.next, ctx.undefined);
    if let Some(store) = done.store {
        let data = store.bytes.get(..usize::from(store.len)).unwrap_or(&store.bytes);
        bus.store(store.addr, data).map_err(Exit::Fault)?;
    }
    *cpu = next;
    if let Some(trap) = done.after {
        return Err(Exit::Trap(trap));
    }
    if single_step {
        return Err(Exit::Trap(Trap::SingleStep));
    }
    Ok(Stepped { undefined })
}

/// 止まる理由が生じるまで、最大 `budget` 個の命令を実行する。
///
/// `gate` があれば、EIP がその範囲に入った時点で、その命令を読まずに止まる。
pub fn run<B: Bus>(cpu: &mut Cpu, bus: &mut B, gate: Option<Gate>, budget: u64) -> Ran {
    let mut steps = 0u64;
    loop {
        if gate.is_some_and(|gate| gate.contains(cpu.eip)) {
            return Ran { exit: Exit::Gate(cpu.eip), steps };
        }
        if steps >= budget {
            return Ran { exit: Exit::Budget, steps };
        }
        match step(cpu, bus) {
            Ok(_) => steps = steps.saturating_add(1),
            Err(exit) => {
                let completed = match exit {
                    Exit::Trap(Trap::Breakpoint | Trap::Overflow | Trap::Interrupt(_) | Trap::SingleStep) => 1,
                    Exit::Trap(Trap::DivideError(_) | Trap::InvalidOpcode | Trap::Privileged | Trap::TooLong)
                    | Exit::Budget
                    | Exit::Gate(_)
                    | Exit::Fault(_)
                    | Exit::Unsupported(_) => 0,
                };
                return Ran { exit, steps: steps.saturating_add(completed) };
            }
        }
    }
}
