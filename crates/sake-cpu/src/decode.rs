//! 命令の解読: バイト列から [`Inst`] を作る。メモリも CPU の状態も読まない。

use crate::inst::{Alu, Atomicity, BitOp, Inst, MemRef, Op, Place, Rep, Seg};
use crate::state::{Reg, RegRef, Width};

mod one_byte;
mod two_byte;
mod x87;

use one_byte::one_byte;
use two_byte::two_byte;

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
    /// 次のバイトを、読み進めずに見る。
    fn peek(&self) -> Result<u8, DecodeError> {
        if self.at >= MAX_LEN {
            return Err(DecodeError::TooLong);
        }
        self.bytes.get(usize::from(self.at)).copied().ok_or(DecodeError::Short)
    }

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
    // メモリと交換する XCHG は、LOCK が無くても不可分 (Intel SDM の XCHG)。
    let implicit = matches!(op, Op::Xchg { a: Place::Mem(_), .. });
    let atomicity = if prefixes.lock || implicit { Atomicity::Locked } else { Atomicity::Plain };
    Ok(Inst { len: cur.at, op, atomicity })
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
        | Op::Into
        | Op::X87(_) => false,
    }
}

/// 命令の終わり (`cur` の現在位置) からの相対で表した分岐先。
fn relative(cur: &Cursor<'_>, eip: u32, offset: u32) -> u32 {
    eip.wrapping_add(u32::from(cur.at)).wrapping_add(offset)
}
