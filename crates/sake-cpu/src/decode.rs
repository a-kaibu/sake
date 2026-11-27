//! 命令の解読: バイト列から [`Inst`] を作る。メモリも CPU の状態も読まない。

use crate::alu::{Cond, Shift};
use crate::inst::{
    Alu, BitIndex, BitOp, Count, FlagOp, Inst, LoopKind, MemRef, MulDiv, Op, Place, Rep, Seg, StrOp, Target, Trap,
    Unary, Value,
};
use crate::state::{Reg, RegRef, Width};

/// 一つの命令の最大のバイト数。
pub const MAX_LEN: u8 = 15;

/// 解読できなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// 渡したバイト列が命令の途中で終わっている。続きを足して解読し直す。
    Short,
    /// 命令は存在するが、この実行器が扱わない。ゲストの誤りではなく、ランタイムの対応範囲である。
    Unsupported,
    /// 命令として定義されていない (#UD)。
    Invalid,
    /// 15 バイトを超える (#GP)。
    TooLong,
}

/// 命令のバイト列を先頭から読む。
struct Cursor<'a> {
    bytes: &'a [u8],
    at: u8,
}

impl Cursor<'_> {
    fn u8(&mut self) -> Result<u8, DecodeError> {
        if self.at >= MAX_LEN {
            return Err(DecodeError::TooLong);
        }
        let byte = *self.bytes.get(usize::from(self.at)).ok_or(DecodeError::Short)?;
        self.at += 1;
        Ok(byte)
    }

    fn u16(&mut self) -> Result<u16, DecodeError> {
        Ok(u16::from_le_bytes([self.u8()?, self.u8()?]))
    }

    fn u32(&mut self) -> Result<u32, DecodeError> {
        Ok(u32::from_le_bytes([self.u8()?, self.u8()?, self.u8()?, self.u8()?]))
    }

    /// 8 ビットの即値を符号拡張して読む。
    fn i8(&mut self) -> Result<u32, DecodeError> {
        Ok(Width::W8.sign_extend(u32::from(self.u8()?)))
    }

    /// 幅 `width` の即値を読む。
    fn imm(&mut self, width: Width) -> Result<u32, DecodeError> {
        Ok(match width {
            Width::W8 => u32::from(self.u8()?),
            Width::W16 => u32::from(self.u16()?),
            Width::W32 => self.u32()?,
        })
    }

    /// 8 ビットの即値を符号拡張し、幅 `width` に切り詰めて読む。
    fn imm8_as(&mut self, width: Width) -> Result<u32, DecodeError> {
        Ok(self.i8()? & width.mask())
    }
}

/// ModRM の r/m の側。
#[derive(Clone, Copy)]
enum Rm {
    Reg(u8),
    Mem(MemRef),
}

impl Rm {
    fn place(self, width: Width) -> Place {
        match self {
            Rm::Reg(bits) => Place::Reg(RegRef::from_bits(width, bits)),
            Rm::Mem(mem) => Place::Mem(mem),
        }
    }

    /// メモリのオペランドだけを許す命令のためのもの。レジスタなら命令は定義されていない。
    fn memory(self) -> Result<MemRef, DecodeError> {
        match self {
            Rm::Reg(_) => Err(DecodeError::Invalid),
            Rm::Mem(mem) => Ok(mem),
        }
    }
}

/// ModRM (と SIB、変位) を読む。reg の欄の 3 ビットと、r/m の側を返す。
fn modrm(cur: &mut Cursor<'_>, seg: Seg) -> Result<(u8, Rm), DecodeError> {
    let byte = cur.u8()?;
    let (mode, reg, rm) = (byte >> 6, (byte >> 3) & 7, byte & 7);
    if mode == 3 {
        return Ok((reg, Rm::Reg(rm)));
    }
    let (base, index) = if rm == 4 {
        let sib = cur.u8()?;
        let (scale, index, base) = (sib >> 6, (sib >> 3) & 7, sib & 7);
        let index = if index == 4 { None } else { Some((Reg::from_bits(index), scale)) };
        let base = if base == 5 && mode == 0 { None } else { Some(Reg::from_bits(base)) };
        (base, index)
    } else if rm == 5 && mode == 0 {
        (None, None)
    } else {
        (Some(Reg::from_bits(rm)), None)
    };
    let disp = match mode {
        0 if base.is_none() => cur.u32()?,
        0 => 0,
        1 => cur.i8()?,
        _ => cur.u32()?,
    };
    Ok((reg, Rm::Mem(MemRef { seg, base, index, disp })))
}

/// 命令の前に付いた接頭辞。
struct Prefixes {
    /// オペランドの幅が 16 ビット。
    narrow: bool,
    lock: bool,
    rep: Rep,
    seg: Seg,
}

impl Prefixes {
    /// 8 ビットでない方の幅。
    const fn wide(&self) -> Width {
        if self.narrow { Width::W16 } else { Width::W32 }
    }

    /// 最下位ビットが 0 なら 8 ビット、1 なら [`Prefixes::wide`] の命令の幅。
    const fn width(&self, opcode: u8) -> Width {
        if opcode & 1 == 0 { Width::W8 } else { self.wide() }
    }

    /// スタックや EIP を 16 ビットで扱う形は、この実行器の対応範囲に無い。
    const fn only_wide(&self) -> Result<(), DecodeError> {
        if self.narrow { Err(DecodeError::Unsupported) } else { Ok(()) }
    }
}

/// `eip` に置かれた命令を解読する。`bytes` は命令の先頭から始まるバイト列で、
/// 命令より長くてよい。
pub fn decode(bytes: &[u8], eip: u32) -> Result<Inst, DecodeError> {
    let mut cur = Cursor { bytes, at: 0 };
    let (prefixes, opcode) = read_prefixes(&mut cur)?;
    finish(cur, &prefixes, opcode, eip)
}

/// 接頭辞を読み、その後の最初の (接頭辞でない) バイトを返す。
fn read_prefixes(cur: &mut Cursor<'_>) -> Result<(Prefixes, u8), DecodeError> {
    let mut prefixes = Prefixes { narrow: false, lock: false, rep: Rep::None, seg: Seg::Flat };
    let opcode = loop {
        let byte = cur.u8()?;
        match byte {
            0x66 => prefixes.narrow = true,
            0x67 => return Err(DecodeError::Unsupported),
            0xF0 => prefixes.lock = true,
            0xF2 => prefixes.rep = Rep::Repne,
            0xF3 => prefixes.rep = Rep::Rep,
            0x26 | 0x2E | 0x36 | 0x3E => prefixes.seg = Seg::Flat,
            0x64 => prefixes.seg = Seg::Fs,
            0x65 => prefixes.seg = Seg::Gs,
            other => break other,
        }
    };
    Ok((prefixes, opcode))
}

/// 命令の番号 `opcode` を読んだ後の続きを解読する。
fn finish(mut cur: Cursor<'_>, prefixes: &Prefixes, opcode: u8, eip: u32) -> Result<Inst, DecodeError> {
    let op = if opcode == 0x0F { two_byte(&mut cur, prefixes, eip)? } else { one_byte(&mut cur, prefixes, opcode, eip)? };
    if prefixes.lock && !lockable(&op) {
        return Err(DecodeError::Invalid);
    }
    Ok(Inst { len: cur.at, op })
}

/// Kani の証明が接頭辞の読み取りを確かめるための入口 (src/proofs.rs)。
#[cfg(kani)]
pub(crate) mod parts {
    use super::{Cursor, DecodeError, read_prefixes};

    /// 接頭辞を読んだ後の位置と、最初の接頭辞でないバイト。
    pub(crate) fn prefixes(bytes: &[u8]) -> Result<(u8, u8), DecodeError> {
        let mut cur = Cursor { bytes, at: 0 };
        let (_, opcode) = read_prefixes(&mut cur)?;
        Ok((cur.at, opcode))
    }
}

/// LOCK を付けてよい命令か (メモリを読んで書き換えるものだけ)。
fn lockable(op: &Op) -> bool {
    let memory = |place: &Place| matches!(place, Place::Mem(_));
    match op {
        Op::Alu { op, dst, .. } => memory(dst) && *op != Alu::Cmp,
        Op::Unary { dst, .. } | Op::Xadd { dst, .. } | Op::Cmpxchg { dst, .. } => memory(dst),
        Op::Xchg { a, .. } => memory(a),
        Op::Bit { op, base, .. } => memory(base) && *op != BitOp::Test,
        Op::Test { .. }
        | Op::Mov { .. }
        | Op::MovExtend { .. }
        | Op::Lea { .. }
        | Op::MulDiv { .. }
        | Op::Imul { .. }
        | Op::Shift { .. }
        | Op::DoubleShift { .. }
        | Op::BitScan { .. }
        | Op::Bswap { .. }
        | Op::Setcc { .. }
        | Op::Cmov { .. }
        | Op::Push { .. }
        | Op::Pop { .. }
        | Op::Pushad
        | Op::Popad
        | Op::Pushfd
        | Op::Popfd
        | Op::Lahf
        | Op::Sahf
        | Op::Flag(_)
        | Op::Extend { .. }
        | Op::SignSplit { .. }
        | Op::Xlat { .. }
        | Op::Call { .. }
        | Op::Jmp { .. }
        | Op::Jcc { .. }
        | Op::Loop { .. }
        | Op::Ret { .. }
        | Op::Leave
        | Op::Str { .. }
        | Op::Nop
        | Op::Trap(_)
        | Op::Into => false,
    }
}

/// 命令の終わり (`cur` の現在位置) からの相対で表した分岐先。
fn relative(cur: &Cursor<'_>, eip: u32, offset: u32) -> u32 {
    eip.wrapping_add(u32::from(cur.at)).wrapping_add(offset)
}

fn accumulator(width: Width) -> RegRef {
    RegRef::low(width, Reg::Eax)
}

fn one_byte(cur: &mut Cursor<'_>, prefixes: &Prefixes, opcode: u8, eip: u32) -> Result<Op, DecodeError> {
    let seg = prefixes.seg;
    let wide = prefixes.wide();
    Ok(match opcode {
        0x00..=0x05
        | 0x08..=0x0D
        | 0x10..=0x15
        | 0x18..=0x1D
        | 0x20..=0x25
        | 0x28..=0x2D
        | 0x30..=0x35
        | 0x38..=0x3D => {
            let op = Alu::from_bits(opcode >> 3);
            let width = prefixes.width(opcode);
            match opcode & 7 {
                0 | 1 => {
                    let (reg, rm) = modrm(cur, seg)?;
                    let src = Value::Place(Place::Reg(RegRef::from_bits(width, reg)));
                    Op::Alu { op, width, dst: rm.place(width), src }
                }
                2 | 3 => {
                    let (reg, rm) = modrm(cur, seg)?;
                    let dst = Place::Reg(RegRef::from_bits(width, reg));
                    Op::Alu { op, width, dst, src: Value::Place(rm.place(width)) }
                }
                _ => Op::Alu { op, width, dst: Place::Reg(accumulator(width)), src: Value::Imm(cur.imm(width)?) },
            }
        }
        0x40..=0x47 => Op::Unary { op: Unary::Inc, width: wide, dst: Place::Reg(RegRef::from_bits(wide, opcode)) },
        0x48..=0x4F => Op::Unary { op: Unary::Dec, width: wide, dst: Place::Reg(RegRef::from_bits(wide, opcode)) },
        0x50..=0x57 => {
            prefixes.only_wide()?;
            Op::Push { src: Value::Place(Place::Reg(RegRef::full(Reg::from_bits(opcode)))) }
        }
        0x58..=0x5F => {
            prefixes.only_wide()?;
            Op::Pop { dst: Place::Reg(RegRef::full(Reg::from_bits(opcode))) }
        }
        0x60 => {
            prefixes.only_wide()?;
            Op::Pushad
        }
        0x61 => {
            prefixes.only_wide()?;
            Op::Popad
        }
        0x68 => {
            prefixes.only_wide()?;
            Op::Push { src: Value::Imm(cur.u32()?) }
        }
        0x6A => {
            prefixes.only_wide()?;
            Op::Push { src: Value::Imm(cur.i8()?) }
        }
        0x69 | 0x6B => {
            let (reg, rm) = modrm(cur, seg)?;
            let b = if opcode == 0x69 { cur.imm(wide)? } else { cur.imm8_as(wide)? };
            Op::Imul { width: wide, dst: RegRef::from_bits(wide, reg), a: rm.place(wide), b: Some(b) }
        }
        0x70..=0x7F => {
            let offset = cur.i8()?;
            Op::Jcc { cond: Cond::from_bits(opcode), target: relative(cur, eip, offset) }
        }
        0x80..=0x83 => {
            let width = prefixes.width(opcode);
            let (reg, rm) = modrm(cur, seg)?;
            let imm = if opcode == 0x81 { cur.imm(width)? } else { cur.imm8_as(width)? };
            Op::Alu { op: Alu::from_bits(reg), width, dst: rm.place(width), src: Value::Imm(imm) }
        }
        0x84 | 0x85 => {
            let width = prefixes.width(opcode);
            let (reg, rm) = modrm(cur, seg)?;
            Op::Test { width, a: rm.place(width), b: Value::Place(Place::Reg(RegRef::from_bits(width, reg))) }
        }
        0x86 | 0x87 => {
            let width = prefixes.width(opcode);
            let (reg, rm) = modrm(cur, seg)?;
            Op::Xchg { width, a: rm.place(width), b: RegRef::from_bits(width, reg) }
        }
        0x88 | 0x89 => {
            let width = prefixes.width(opcode);
            let (reg, rm) = modrm(cur, seg)?;
            Op::Mov { width, dst: rm.place(width), src: Value::Place(Place::Reg(RegRef::from_bits(width, reg))) }
        }
        0x8A | 0x8B => {
            let width = prefixes.width(opcode);
            let (reg, rm) = modrm(cur, seg)?;
            Op::Mov { width, dst: Place::Reg(RegRef::from_bits(width, reg)), src: Value::Place(rm.place(width)) }
        }
        0x8D => {
            let (reg, rm) = modrm(cur, seg)?;
            Op::Lea { dst: RegRef::from_bits(wide, reg), mem: rm.memory()? }
        }
        0x8F => {
            prefixes.only_wide()?;
            let (reg, rm) = modrm(cur, seg)?;
            if reg != 0 {
                return Err(DecodeError::Invalid);
            }
            Op::Pop { dst: rm.place(Width::W32) }
        }
        0x90 => Op::Nop,
        0x91..=0x97 => Op::Xchg { width: wide, a: Place::Reg(accumulator(wide)), b: RegRef::from_bits(wide, opcode) },
        0x98 => Op::Extend { narrow: prefixes.narrow },
        0x99 => Op::SignSplit { narrow: prefixes.narrow },
        0x9C => {
            prefixes.only_wide()?;
            Op::Pushfd
        }
        0x9D => {
            prefixes.only_wide()?;
            Op::Popfd
        }
        0x9E => Op::Sahf,
        0x9F => Op::Lahf,
        0xA0..=0xA3 => {
            let width = prefixes.width(opcode);
            let mem = Place::Mem(MemRef { seg, base: None, index: None, disp: cur.u32()? });
            let acc = Place::Reg(accumulator(width));
            if opcode < 0xA2 {
                Op::Mov { width, dst: acc, src: Value::Place(mem) }
            } else {
                Op::Mov { width, dst: mem, src: Value::Place(acc) }
            }
        }
        0xA4..=0xA7 | 0xAA..=0xAF => {
            let op = match opcode {
                0xA4 | 0xA5 => StrOp::Movs,
                0xA6 | 0xA7 => StrOp::Cmps,
                0xAA | 0xAB => StrOp::Stos,
                0xAC | 0xAD => StrOp::Lods,
                _ => StrOp::Scas,
            };
            Op::Str { op, width: prefixes.width(opcode), rep: prefixes.rep, seg }
        }
        0xA8 | 0xA9 => {
            let width = prefixes.width(opcode);
            Op::Test { width, a: Place::Reg(accumulator(width)), b: Value::Imm(cur.imm(width)?) }
        }
        0xB0..=0xB7 => {
            let dst = Place::Reg(RegRef::from_bits(Width::W8, opcode));
            Op::Mov { width: Width::W8, dst, src: Value::Imm(cur.imm(Width::W8)?) }
        }
        0xB8..=0xBF => {
            Op::Mov { width: wide, dst: Place::Reg(RegRef::from_bits(wide, opcode)), src: Value::Imm(cur.imm(wide)?) }
        }
        0xC0 | 0xC1 | 0xD0..=0xD3 => {
            let width = prefixes.width(opcode);
            let (reg, rm) = modrm(cur, seg)?;
            let count = match opcode {
                0xC0 | 0xC1 => Count::Imm(cur.u8()?),
                0xD0 | 0xD1 => Count::Imm(1),
                _ => Count::Cl,
            };
            Op::Shift { op: Shift::from_bits(reg), width, dst: rm.place(width), count }
        }
        0xC2 => {
            prefixes.only_wide()?;
            Op::Ret { pop: cur.u16()? }
        }
        0xC3 => {
            prefixes.only_wide()?;
            Op::Ret { pop: 0 }
        }
        0xC6 | 0xC7 => {
            let width = prefixes.width(opcode);
            let (reg, rm) = modrm(cur, seg)?;
            if reg != 0 {
                return Err(DecodeError::Invalid);
            }
            Op::Mov { width, dst: rm.place(width), src: Value::Imm(cur.imm(width)?) }
        }
        0xC9 => {
            prefixes.only_wide()?;
            Op::Leave
        }
        0xCC => Op::Trap(Trap::Breakpoint),
        0xCD => Op::Trap(Trap::Interrupt(cur.u8()?)),
        0xCE => Op::Into,
        0xD7 => Op::Xlat { seg },
        0xE0..=0xE3 => {
            prefixes.only_wide()?;
            let kind = match opcode {
                0xE0 => LoopKind::Loopne,
                0xE1 => LoopKind::Loope,
                0xE2 => LoopKind::Loop,
                _ => LoopKind::Jecxz,
            };
            let offset = cur.i8()?;
            Op::Loop { kind, target: relative(cur, eip, offset) }
        }
        0xE8 => {
            prefixes.only_wide()?;
            let offset = cur.u32()?;
            Op::Call { target: Target::Direct(relative(cur, eip, offset)) }
        }
        0xE9 => {
            prefixes.only_wide()?;
            let offset = cur.u32()?;
            Op::Jmp { target: Target::Direct(relative(cur, eip, offset)) }
        }
        0xEB => {
            let offset = cur.i8()?;
            Op::Jmp { target: Target::Direct(relative(cur, eip, offset)) }
        }
        // 入出力、HLT、CLI、STI は利用者のコードには許されない。
        0x6C..=0x6F | 0xE4..=0xE7 | 0xEC..=0xEF | 0xF4 | 0xFA | 0xFB => Op::Trap(Trap::Privileged),
        0xF5 => Op::Flag(FlagOp::Cmc),
        0xF6 | 0xF7 => {
            let width = prefixes.width(opcode);
            let (reg, rm) = modrm(cur, seg)?;
            let place = rm.place(width);
            match reg {
                0 | 1 => Op::Test { width, a: place, b: Value::Imm(cur.imm(width)?) },
                2 => Op::Unary { op: Unary::Not, width, dst: place },
                3 => Op::Unary { op: Unary::Neg, width, dst: place },
                4 => Op::MulDiv { op: MulDiv::Mul, width, src: place },
                5 => Op::MulDiv { op: MulDiv::Imul, width, src: place },
                6 => Op::MulDiv { op: MulDiv::Div, width, src: place },
                _ => Op::MulDiv { op: MulDiv::Idiv, width, src: place },
            }
        }
        0xF8 => Op::Flag(FlagOp::Clc),
        0xF9 => Op::Flag(FlagOp::Stc),
        0xFC => Op::Flag(FlagOp::Cld),
        0xFD => Op::Flag(FlagOp::Std),
        0xFE | 0xFF => {
            let width = prefixes.width(opcode);
            let (reg, rm) = modrm(cur, seg)?;
            match (opcode, reg) {
                (_, 0) => Op::Unary { op: Unary::Inc, width, dst: rm.place(width) },
                (_, 1) => Op::Unary { op: Unary::Dec, width, dst: rm.place(width) },
                (0xFF, 2) => {
                    prefixes.only_wide()?;
                    Op::Call { target: Target::Indirect(rm.place(Width::W32)) }
                }
                (0xFF, 4) => {
                    prefixes.only_wide()?;
                    Op::Jmp { target: Target::Indirect(rm.place(Width::W32)) }
                }
                (0xFF, 6) => {
                    prefixes.only_wide()?;
                    Op::Push { src: Value::Place(rm.place(Width::W32)) }
                }
                // セグメントをまたぐ呼び出しと分岐。
                (0xFF, 3 | 5) => return Err(DecodeError::Unsupported),
                _ => return Err(DecodeError::Invalid),
            }
        }
        // セグメントレジスタ、BCD、BOUND、ARPL、セグメントをまたぐ分岐、ENTER、x87、IRET、INT1。
        0x06 | 0x07 | 0x0E | 0x16 | 0x17 | 0x1E | 0x1F | 0x27 | 0x2F | 0x37 | 0x3F | 0x62 | 0x63 | 0x8C | 0x8E
        | 0x9A | 0x9B | 0xC4 | 0xC5 | 0xC8 | 0xCA | 0xCB | 0xCF | 0xD4 | 0xD5 | 0xD6 | 0xD8..=0xDF | 0xEA | 0xF1 => {
            return Err(DecodeError::Unsupported);
        }
        // 接頭辞と 2 バイト命令の先頭は、ここへ来る前に読み終えている。
        0x0F | 0x26 | 0x2E | 0x36 | 0x3E | 0x64..=0x67 | 0xF0 | 0xF2 | 0xF3 => return Err(DecodeError::Invalid),
    })
}

fn two_byte(cur: &mut Cursor<'_>, prefixes: &Prefixes, eip: u32) -> Result<Op, DecodeError> {
    let seg = prefixes.seg;
    let wide = prefixes.wide();
    let opcode = cur.u8()?;
    // F2・F3 つきの 2 バイト命令は別の命令 (POPCNT、TZCNT、LZCNT、SSE) を表す。
    if prefixes.rep != Rep::None {
        return Err(DecodeError::Unsupported);
    }
    Ok(match opcode {
        0x0B => Op::Trap(Trap::InvalidOpcode),
        0x1F => {
            let (_, rm) = modrm(cur, seg)?;
            let _ = rm.place(wide);
            Op::Nop
        }
        0x40..=0x4F => {
            let (reg, rm) = modrm(cur, seg)?;
            Op::Cmov { cond: Cond::from_bits(opcode), width: wide, dst: RegRef::from_bits(wide, reg), src: rm.place(wide) }
        }
        0x80..=0x8F => {
            prefixes.only_wide()?;
            let offset = cur.u32()?;
            Op::Jcc { cond: Cond::from_bits(opcode), target: relative(cur, eip, offset) }
        }
        0x90..=0x9F => {
            let (_, rm) = modrm(cur, seg)?;
            Op::Setcc { cond: Cond::from_bits(opcode), dst: rm.place(Width::W8) }
        }
        0xA3 | 0xAB | 0xB3 | 0xBB => {
            let op = match opcode {
                0xA3 => BitOp::Test,
                0xAB => BitOp::Set,
                0xB3 => BitOp::Reset,
                _ => BitOp::Complement,
            };
            let (reg, rm) = modrm(cur, seg)?;
            Op::Bit { op, width: wide, base: rm.place(wide), index: BitIndex::Reg(RegRef::from_bits(wide, reg)) }
        }
        0xBA => {
            let (reg, rm) = modrm(cur, seg)?;
            let op = match reg {
                4 => BitOp::Test,
                5 => BitOp::Set,
                6 => BitOp::Reset,
                7 => BitOp::Complement,
                _ => return Err(DecodeError::Invalid),
            };
            Op::Bit { op, width: wide, base: rm.place(wide), index: BitIndex::Imm(cur.u8()?) }
        }
        0xA4 | 0xA5 | 0xAC | 0xAD => {
            let (reg, rm) = modrm(cur, seg)?;
            let count = if opcode & 1 == 0 { Count::Imm(cur.u8()?) } else { Count::Cl };
            let src = RegRef::from_bits(wide, reg);
            Op::DoubleShift { left: opcode < 0xA8, width: wide, dst: rm.place(wide), src, count }
        }
        0xAF => {
            let (reg, rm) = modrm(cur, seg)?;
            Op::Imul { width: wide, dst: RegRef::from_bits(wide, reg), a: rm.place(wide), b: None }
        }
        0xB0 | 0xB1 => {
            let width = prefixes.width(opcode);
            let (reg, rm) = modrm(cur, seg)?;
            Op::Cmpxchg { width, dst: rm.place(width), src: RegRef::from_bits(width, reg) }
        }
        0xB6 | 0xB7 | 0xBE | 0xBF => {
            let from = prefixes.width(opcode);
            let from = if from == Width::W8 { Width::W8 } else { Width::W16 };
            let (reg, rm) = modrm(cur, seg)?;
            Op::MovExtend {
                signed: opcode >= 0xBE,
                width: wide,
                from,
                dst: RegRef::from_bits(wide, reg),
                src: rm.place(from),
            }
        }
        0xBC | 0xBD => {
            let (reg, rm) = modrm(cur, seg)?;
            Op::BitScan { reverse: opcode == 0xBD, width: wide, dst: RegRef::from_bits(wide, reg), src: rm.place(wide) }
        }
        0xC0 | 0xC1 => {
            let width = prefixes.width(opcode);
            let (reg, rm) = modrm(cur, seg)?;
            Op::Xadd { width, dst: rm.place(width), src: RegRef::from_bits(width, reg) }
        }
        0xC8..=0xCF => {
            prefixes.only_wide()?;
            Op::Bswap { reg: Reg::from_bits(opcode) }
        }
        0x00..=0x0A
        | 0x0C..=0x1E
        | 0x20..=0x3F
        | 0x50..=0x7F
        | 0xA0..=0xA2
        | 0xA6..=0xAA
        | 0xAE
        | 0xB2
        | 0xB4
        | 0xB5
        | 0xB8
        | 0xB9
        | 0xC2..=0xC7
        | 0xD0..=0xFF => return Err(DecodeError::Unsupported),
    })
}
