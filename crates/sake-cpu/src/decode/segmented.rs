//! セグメントのあるコード ([`crate::segmented`]) の命令の解読。
//!
//! 既定の幅 (番地とオペランド) は CS が決め、0x66・0x67 は既定と逆の幅にする。幅やセグメントで形の変わる命令を先に
//! ここで読み、残りは平らなコードと同じ番号の表 ([`super::one_byte`]・[`super::two_byte`]) で読む。

use crate::alu::{Bcd, Cond};
use crate::inst::{AddrSize, Atomicity, Place, Rep, Seg, Target, Value};
use crate::segmented::SegReg;
use crate::segmented::inst::{FarTarget, Port, SegInst, SegOp};
use crate::state::{RegRef, Width};

use super::one_byte::{loop_kind, one_byte, string_op};
use super::two_byte::two_byte;
use super::{Cursor, DecodeError, Prefixes, Rm, atomicity, modrm, near_target, short_target};

/// CS の中の位置 `eip` に置かれた命令を解読する。`code` は CS の既定の幅。`bytes` は命令の先頭から始まるバイト列で、
/// 命令より長くてよい。
///
/// # 契約
/// - 拒む: [`super::decode`] と同じ (バイト列が途中で終われば `Short`、扱わない命令は `Unsupported`、定義されていない命令は `Invalid`、15 バイトを超えれば `TooLong`)
/// - 後: 先頭の命令の長さ・オペランドのセグメント・意味・不可分か。分岐先は CS の中の位置で、オペランドの幅が 16 ビットなら 2^16 で回る @test(sake-cpu::iced any_bytes_agree_with_iced) @test(sake-cpu::iced every_two_byte_opcode_and_modrm_agrees_with_iced)
pub fn decode(bytes: &[u8], eip: u32, code: AddrSize) -> Result<SegInst, DecodeError> {
    let mut cur = Cursor::new(bytes);
    let (prefixes, segment, opcode) = read_prefixes(&mut cur, code)?;
    let (op, atomicity) = match shaped(&mut cur, &prefixes, opcode, eip)? {
        // ここで読む命令は、どれも LOCK を付けられない。
        Some(_) if prefixes.lock => return Err(DecodeError::Invalid),
        Some(op) => (op, Atomicity::Plain),
        None => {
            let op = if opcode == 0x0F { two_byte(&mut cur, &prefixes, eip)? } else { one_byte(&mut cur, &prefixes, opcode, eip)? };
            let atomicity = atomicity(&prefixes, &op)?;
            (SegOp::Flat(op), atomicity)
        }
    };
    let segment = match segment {
        Some(segment) => segment,
        None if cur.stack_based => SegReg::Ss,
        None => SegReg::Ds,
    };
    Ok(SegInst { len: cur.at, segment, op, atomicity })
}

/// 接頭辞を読み、セグメントの指定と、最初の接頭辞でないバイトを返す。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], code: AddrSize) -> Result<(Prefixes, Option<SegReg>, u8), DecodeError>[#ok]
    ensures cur: Cursor[len, #out], at <= out, ok => at < out)]
fn read_prefixes(cur: &mut Cursor<'_>, code: AddrSize) -> Result<(Prefixes, Option<SegReg>, u8), DecodeError> {
    let short = matches!(code, AddrSize::A16);
    let mut prefixes = Prefixes { narrow: short, size_prefix: false, lock: false, rep: Rep::None, seg: Seg::Flat, addr: code };
    let mut segment = None;
    let opcode = loop {
        let byte = cur.u8()?;
        match byte {
            0x66 => {
                prefixes.narrow = !short;
                prefixes.size_prefix = true;
            }
            0x67 => prefixes.addr = if short { AddrSize::A32 } else { AddrSize::A16 },
            0xF0 => prefixes.lock = true,
            0xF2 => prefixes.rep = Rep::Repne,
            0xF3 => prefixes.rep = Rep::Rep,
            0x26 => segment = Some(SegReg::Es),
            0x2E => segment = Some(SegReg::Cs),
            0x36 => segment = Some(SegReg::Ss),
            0x3E => segment = Some(SegReg::Ds),
            0x64 => segment = Some(SegReg::Fs),
            0x65 => segment = Some(SegReg::Gs),
            other => break other,
        }
    };
    Ok((prefixes, segment, opcode))
}

/// 命令の中の遠いポインタ (位置、セレクターの順) を読む。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes) -> Result<FarTarget, DecodeError>
    ensures cur: Cursor[len, #out], at <= out)]
fn far_target(cur: &mut Cursor<'_>, prefixes: &Prefixes) -> Result<FarTarget, DecodeError> {
    let offset = cur.imm(prefixes.wide())?;
    let selector = cur.u16()?;
    Ok(FarTarget::Direct { selector, offset })
}

/// ModRM の遠いポインタの読み込み (LDS など)。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, reg: SegReg) -> Result<SegOp, DecodeError>
    ensures cur: Cursor[len, #out], at <= out)]
fn load_far(cur: &mut Cursor<'_>, prefixes: &Prefixes, reg: SegReg) -> Result<SegOp, DecodeError> {
    let width = prefixes.wide();
    let (field, rm) = modrm(cur, prefixes)?;
    Ok(SegOp::LoadFar { width, reg, dst: RegRef::from_bits(width, field), mem: rm.memory()? })
}

/// 幅やセグメントで形の変わる命令を読む。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, opcode: u8, eip: u32) -> Result<Option<SegOp>, DecodeError>
    ensures cur: Cursor[len, #out], at <= out)]
fn shaped(cur: &mut Cursor<'_>, prefixes: &Prefixes, opcode: u8, eip: u32) -> Result<Option<SegOp>, DecodeError> {
    let width = prefixes.wide();
    let addr = prefixes.addr;
    let stack = |bits: u8| Place::Reg(RegRef::from_bits(width, bits));
    Ok(Some(match opcode {
        0x06 => SegOp::PushSeg { width, reg: SegReg::Es },
        0x0E => SegOp::PushSeg { width, reg: SegReg::Cs },
        0x16 => SegOp::PushSeg { width, reg: SegReg::Ss },
        0x1E => SegOp::PushSeg { width, reg: SegReg::Ds },
        0x07 => SegOp::PopSeg { width, reg: SegReg::Es },
        0x17 => SegOp::PopSeg { width, reg: SegReg::Ss },
        0x1F => SegOp::PopSeg { width, reg: SegReg::Ds },
        0x0F => return shaped_two_byte(cur, prefixes, eip),
        0x27 => SegOp::Bcd(Bcd::Daa),
        0x2F => SegOp::Bcd(Bcd::Das),
        0x37 => SegOp::Bcd(Bcd::Aaa),
        0x3F => SegOp::Bcd(Bcd::Aas),
        0xD4 => SegOp::Bcd(Bcd::Aam(cur.u8()?)),
        0xD5 => SegOp::Bcd(Bcd::Aad(cur.u8()?)),
        0xD6 => SegOp::Salc,
        0x50..=0x57 => SegOp::Push { width, src: Value::Place(stack(opcode)) },
        0x58..=0x5F => SegOp::Pop { width, dst: stack(opcode) },
        0x60 => SegOp::PushAll { width },
        0x61 => SegOp::PopAll { width },
        0x62 => {
            let (reg, rm) = modrm(cur, prefixes)?;
            SegOp::Bound { width, index: RegRef::from_bits(width, reg), mem: rm.memory()? }
        }
        0x68 => SegOp::Push { width, src: Value::Imm(cur.imm(width)?) },
        0x6A => SegOp::Push { width, src: Value::Imm(cur.imm8_as(width)?) },
        // 口の幅は 32 ビットまでで、0x66 が選ぶ。
        0x6C | 0x6D => SegOp::InStr { width: prefixes.width(opcode), repeated: prefixes.rep != Rep::None, addr },
        0x6E | 0x6F => SegOp::OutStr { width: prefixes.width(opcode), repeated: prefixes.rep != Rep::None, addr },
        0x70..=0x7F => SegOp::Jcc { cond: Cond::from_bits(opcode), target: short_target(cur, prefixes, eip)? },
        0x8C => {
            let (reg, rm) = modrm(cur, prefixes)?;
            let reg = SegReg::from_bits(reg).ok_or(DecodeError::Invalid)?;
            // メモリへは幅に依らず 16 ビットを書く。
            let (width, dst) = match rm {
                Rm::Reg(_) => (width, rm.place(width)),
                Rm::Mem(_) => (Width::W16, rm.place(Width::W16)),
            };
            SegOp::StoreSeg { width, dst, reg }
        }
        0x8E => {
            let (reg, rm) = modrm(cur, prefixes)?;
            match SegReg::from_bits(reg) {
                None | Some(SegReg::Cs) => return Err(DecodeError::Invalid),
                Some(reg) => SegOp::LoadSeg { reg, src: rm.place(Width::W16) },
            }
        }
        0x8F => {
            let (reg, rm) = modrm(cur, prefixes)?;
            if reg != 0 {
                return Err(DecodeError::Invalid);
            }
            SegOp::Pop { width, dst: rm.place(width) }
        }
        0x9A => SegOp::CallFar { width, target: far_target(cur, prefixes)? },
        0xEA => SegOp::JmpFar { width, target: far_target(cur, prefixes)? },
        0x9C => SegOp::PushFlags { width },
        0x9D => SegOp::PopFlags { width },
        0xA4..=0xA7 | 0xAA..=0xAF => {
            SegOp::Str { op: string_op(opcode), width: prefixes.width(opcode), rep: prefixes.rep, addr }
        }
        0xC2 => SegOp::Ret { width, pop: cur.u16()? },
        0xC3 => SegOp::Ret { width, pop: 0 },
        0xCA => SegOp::RetFar { width, pop: cur.u16()? },
        0xCB => SegOp::RetFar { width, pop: 0 },
        0xCF => SegOp::Iret { width },
        0xC4 => load_far(cur, prefixes, SegReg::Es)?,
        0xC5 => load_far(cur, prefixes, SegReg::Ds)?,
        // XABORT・XBEGIN は、RTM の無い CPU (16 ビットのコードの動く全ての CPU) では #UD。
        0xC6 | 0xC7 if cur.peek()? == 0xF8 => return Err(DecodeError::Invalid),
        0xC8 => {
            let size = cur.u16()?;
            SegOp::Enter { width, size, level: cur.u8()? % 32 }
        }
        0xC9 => SegOp::Leave { width },
        0xCC => SegOp::Int(3),
        0xCD => SegOp::Int(cur.u8()?),
        0xCE => SegOp::Into,
        0xF1 => SegOp::Int(1),
        0xE0..=0xE3 => {
            SegOp::Loop { kind: loop_kind(opcode), target: short_target(cur, prefixes, eip)?, addr }
        }
        0xE4 | 0xE5 => SegOp::In { width: prefixes.width(opcode), port: Port::Imm(cur.u8()?) },
        0xE6 | 0xE7 => SegOp::Out { width: prefixes.width(opcode), port: Port::Imm(cur.u8()?) },
        0xEC | 0xED => SegOp::In { width: prefixes.width(opcode), port: Port::Dx },
        0xEE | 0xEF => SegOp::Out { width: prefixes.width(opcode), port: Port::Dx },
        0xE8 => SegOp::Call { width, target: Target::Direct(near_target(cur, prefixes, eip)?) },
        0xE9 => SegOp::Jmp { width, target: Target::Direct(near_target(cur, prefixes, eip)?) },
        0xEB => SegOp::Jmp { width, target: Target::Direct(short_target(cur, prefixes, eip)?) },
        0xF4 => SegOp::Hlt,
        0xFA => SegOp::Cli,
        0xFB => SegOp::Sti,
        // INC・DEC (reg が 0・1) と、定義されていない 7 は平らな表が読む。
        0xFF if (cur.peek()? / 8) % 8 >= 2 && (cur.peek()? / 8) % 8 != 7 => {
            let (reg, rm) = modrm(cur, prefixes)?;
            match reg {
                2 => SegOp::Call { width, target: Target::Indirect(rm.place(width)) },
                3 => SegOp::CallFar { width, target: FarTarget::Indirect(rm.memory()?) },
                4 => SegOp::Jmp { width, target: Target::Indirect(rm.place(width)) },
                5 => SegOp::JmpFar { width, target: FarTarget::Indirect(rm.memory()?) },
                _ => SegOp::Push { width, src: Value::Place(rm.place(width)) },
            }
        }
        _ => return Ok(None),
    }))
}

/// 0x0F で始まる、幅やセグメントで形の変わる命令を読む。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, eip: u32) -> Result<Option<SegOp>, DecodeError>
    ensures cur: Cursor[len, #out], at <= out)]
fn shaped_two_byte(cur: &mut Cursor<'_>, prefixes: &Prefixes, eip: u32) -> Result<Option<SegOp>, DecodeError> {
    let width = prefixes.wide();
    let opcode = cur.peek()?;
    if !matches!(opcode, 0x06 | 0x80..=0x8F | 0xA0 | 0xA1 | 0xA8 | 0xA9 | 0xB2 | 0xB4 | 0xB5) {
        return Ok(None);
    }
    cur.u8()?;
    Ok(Some(match opcode {
        0x06 => SegOp::Clts,
        0xA0 => SegOp::PushSeg { width, reg: SegReg::Fs },
        0xA1 => SegOp::PopSeg { width, reg: SegReg::Fs },
        0xA8 => SegOp::PushSeg { width, reg: SegReg::Gs },
        0xA9 => SegOp::PopSeg { width, reg: SegReg::Gs },
        0xB2 => load_far(cur, prefixes, SegReg::Ss)?,
        0xB4 => load_far(cur, prefixes, SegReg::Fs)?,
        0xB5 => load_far(cur, prefixes, SegReg::Gs)?,
        _ => SegOp::Jcc { cond: Cond::from_bits(opcode), target: near_target(cur, prefixes, eip)? },
    }))
}

#[cfg(test)]
mod tests;
