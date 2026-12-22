//! 1 バイトの命令の番号 (0x0F 以外) の続き。

use crate::alu::{Cond, Shift};
use crate::inst::x87::X87;
use crate::inst::{AddrSize, Alu, Count, FlagOp, LoopKind, MemRef, MulDiv, Op, Place, StrOp, Target, Trap, Unary, Value};
use crate::segmented::SegReg;
use crate::state::{Reg, RegRef, Width};

use super::{Cursor, DecodeError, Prefixes, Rm, modrm, near_target, short_target};

/// 文字列命令の番号 (A4 から A7・AA から AF) の種類。
///
/// # 契約
/// - 後: A4・A5 は MOVS、A6・A7 は CMPS、AA・AB は STOS、AC・AD は LODS、他は SCAS
///
/// 篩型で絞らない: 呼ぶ側が番号を選り分けた後で、戻り値は列挙型
#[flux_rs::spec(fn(u8) -> StrOp)]
pub(super) const fn string_op(opcode: u8) -> StrOp {
    match opcode {
        0xA4 | 0xA5 => StrOp::Movs,
        0xA6 | 0xA7 => StrOp::Cmps,
        0xAA | 0xAB => StrOp::Stos,
        0xAC | 0xAD => StrOp::Lods,
        _ => StrOp::Scas,
    }
}

/// ECX (CX) を数える分岐の番号 (E0 から E3) の種類。
///
/// # 契約
/// - 後: E0 は LOOPNE、E1 は LOOPE、E2 は LOOP、他は JECXZ
///
/// 篩型で絞らない: 呼ぶ側が番号を選り分けた後で、戻り値は列挙型
#[flux_rs::spec(fn(u8) -> LoopKind)]
pub(super) const fn loop_kind(opcode: u8) -> LoopKind {
    match opcode {
        0xE0 => LoopKind::Loopne,
        0xE1 => LoopKind::Loope,
        0xE2 => LoopKind::Loop,
        _ => LoopKind::Jecxz,
    }
}

/// # 契約
/// - 前: `cur` は接頭辞と番号 `opcode` を読み終えた位置 @caller、`opcode` は 0x0F 以外 @flux
/// - 拒む: 続きを読めなければ `u8` と同じ誤り、扱わない命令は `Unsupported`、定義されていない命令は `Invalid`
/// - 後: 1 バイトの番号 `opcode` の命令の意味。分岐先は `eip` と命令の終わりから決める
/// - 変える: cur.at, cur.stack_based
/// - 失敗: 変えうる cur.at, cur.stack_based — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる
#[inline]
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, opcode: u8{v: v != 15}, eip: u32) -> Result<Op, DecodeError>
    ensures cur: Cursor[len, #out], at <= out)]
pub(super) fn one_byte(cur: &mut Cursor<'_>, prefixes: &Prefixes, opcode: u8, eip: u32) -> Result<Op, DecodeError> {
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
                    let (reg, rm) = modrm(cur, prefixes)?;
                    let src = Value::Place(Place::Reg(RegRef::from_bits(width, reg)));
                    Op::Alu { op, width, dst: rm.place(width), src }
                }
                2 | 3 => {
                    let (reg, rm) = modrm(cur, prefixes)?;
                    let dst = Place::Reg(RegRef::from_bits(width, reg));
                    Op::Alu { op, width, dst, src: Value::Place(rm.place(width)) }
                }
                _ => Op::Alu { op, width, dst: Place::Reg(RegRef::accumulator(width)), src: Value::Imm(cur.imm(width)?) },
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
            let (reg, rm) = modrm(cur, prefixes)?;
            let b = if opcode == 0x69 { cur.imm(wide)? } else { cur.imm8_as(wide)? };
            Op::Imul { width: wide, dst: RegRef::from_bits(wide, reg), a: rm.place(wide), b: Some(b) }
        }
        0x70..=0x7F => {
            Op::Jcc { cond: Cond::from_bits(opcode), target: short_target(cur, prefixes, eip)? }
        }
        0x80..=0x83 => {
            let width = prefixes.width(opcode);
            let (reg, rm) = modrm(cur, prefixes)?;
            let imm = if opcode == 0x81 { cur.imm(width)? } else { cur.imm8_as(width)? };
            Op::Alu { op: Alu::from_bits(reg), width, dst: rm.place(width), src: Value::Imm(imm) }
        }
        0x84 | 0x85 => {
            let width = prefixes.width(opcode);
            let (reg, rm) = modrm(cur, prefixes)?;
            Op::Test { width, a: rm.place(width), b: Value::Place(Place::Reg(RegRef::from_bits(width, reg))) }
        }
        0x86 | 0x87 => {
            let width = prefixes.width(opcode);
            let (reg, rm) = modrm(cur, prefixes)?;
            Op::Xchg { width, a: rm.place(width), b: RegRef::from_bits(width, reg) }
        }
        0x88 | 0x89 => {
            let width = prefixes.width(opcode);
            let (reg, rm) = modrm(cur, prefixes)?;
            Op::Mov { width, dst: rm.place(width), src: Value::Place(Place::Reg(RegRef::from_bits(width, reg))) }
        }
        0x8A | 0x8B => {
            let width = prefixes.width(opcode);
            let (reg, rm) = modrm(cur, prefixes)?;
            Op::Mov { width, dst: Place::Reg(RegRef::from_bits(width, reg)), src: Value::Place(rm.place(width)) }
        }
        0x8C => {
            let (reg, rm) = modrm(cur, prefixes)?;
            let src = SegReg::from_bits(reg).ok_or(DecodeError::Invalid)?;
            Op::StoreSegment { width: wide, dst: rm.place(wide), src }
        }
        0x8E => {
            let (reg, rm) = modrm(cur, prefixes)?;
            // CS は MOV で書けない (#UD)。
            match SegReg::from_bits(reg) {
                None | Some(SegReg::Cs) => return Err(DecodeError::Invalid),
                Some(dst @ (SegReg::Es | SegReg::Ss | SegReg::Ds | SegReg::Fs | SegReg::Gs)) => Op::LoadSegment { dst, src: rm.place(Width::W16) },
            }
        }
        0x8D => {
            let (reg, rm) = modrm(cur, prefixes)?;
            Op::Lea { dst: RegRef::from_bits(wide, reg), mem: rm.memory()? }
        }
        0x8F => {
            prefixes.only_wide()?;
            // 続くバイトの下 5 ビットが 8 以上なら、AMD の XOP の接頭辞 (POP の ModRM の reg は 0 で、
            // 下 5 ビットは 8 未満)。#UD になるかは CPU の機能で決まり、CPU の機能の表 (CPUID) を
            // 持たないので、扱わない命令とする (iced-x86 との突き合わせ tests/iced.rs)。
            if cur.peek()? & 0x1F >= 8 {
                return Err(DecodeError::Unsupported);
            }
            let (reg, rm) = modrm(cur, prefixes)?;
            if reg != 0 {
                return Err(DecodeError::Invalid);
            }
            Op::Pop { dst: rm.place(Width::W32) }
        }
        0x90 => Op::Nop,
        0x91..=0x97 => Op::Xchg { width: wide, a: Place::Reg(RegRef::accumulator(wide)), b: RegRef::from_bits(wide, opcode) },
        0x98 => Op::Extend { narrow: prefixes.narrow },
        0x99 => Op::SignSplit { narrow: prefixes.narrow },
        0x9C => Op::Pushf { narrow: prefixes.narrow },
        0x9D => Op::Popf { narrow: prefixes.narrow },
        0x9E => Op::Sahf,
        0x9F => Op::Lahf,
        0xA0..=0xA3 => {
            let width = prefixes.width(opcode);
            // 番地の幅が 16 ビットなら変位も 16 ビット。
            let disp = match prefixes.addr {
                AddrSize::A32 => cur.u32()?,
                AddrSize::A16 => u32::from(cur.u16()?),
            };
            let mem = Place::Mem(MemRef { seg, base: None, index: None, disp, addr: prefixes.addr });
            let acc = Place::Reg(RegRef::accumulator(width));
            if opcode < 0xA2 {
                Op::Mov { width, dst: acc, src: Value::Place(mem) }
            } else {
                Op::Mov { width, dst: mem, src: Value::Place(acc) }
            }
        }
        0xA4..=0xA7 | 0xAA..=0xAF => {
            Op::Str { op: string_op(opcode), width: prefixes.width(opcode), rep: prefixes.rep, seg, addr: prefixes.addr }
        }
        0xA8 | 0xA9 => {
            let width = prefixes.width(opcode);
            Op::Test { width, a: Place::Reg(RegRef::accumulator(width)), b: Value::Imm(cur.imm(width)?) }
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
            let (reg, rm) = modrm(cur, prefixes)?;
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
            let (reg, rm) = modrm(cur, prefixes)?;
            // C6 F8 (XABORT) と C7 F8 (XBEGIN) は RTM の命令で、#UD になるかは CPU の機能で
            // 決まる。CPU の機能の表 (CPUID) を持たないので、扱わない命令とする。
            if reg == 7 && matches!(rm, Rm::Reg(0)) {
                return Err(DecodeError::Unsupported);
            }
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
        0xD7 => Op::Xlat { seg, addr: prefixes.addr },
        0xE0..=0xE3 => {
            Op::Loop { kind: loop_kind(opcode), target: short_target(cur, prefixes, eip)?, addr: prefixes.addr }
        }
        0xE8 => {
            prefixes.only_wide()?;
            Op::Call { target: Target::Direct(near_target(cur, prefixes, eip)?) }
        }
        0xE9 => {
            Op::Jmp { target: Target::Direct(near_target(cur, prefixes, eip)?) }
        }
        0xEB => {
            Op::Jmp { target: Target::Direct(short_target(cur, prefixes, eip)?) }
        }
        // 入出力、HLT、CLI、STI は利用者のコードには許されない。即値の口の番号 (E4..E7) も命令の
        // 一部で、長さに数える (iced-x86 との突き合わせ tests/iced.rs)。
        0xE4..=0xE7 => {
            cur.u8()?;
            Op::Trap(Trap::Privileged)
        }
        0x6C..=0x6F | 0xEC..=0xEF | 0xF4 | 0xFA | 0xFB => Op::Trap(Trap::Privileged),
        0xF5 => Op::Flag(FlagOp::Cmc),
        0xF6 | 0xF7 => {
            let width = prefixes.width(opcode);
            let (reg, rm) = modrm(cur, prefixes)?;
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
            let (reg, rm) = modrm(cur, prefixes)?;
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
        0x9B => Op::X87(X87::Wait),
        0xD8..=0xDF => super::x87::x87(cur, prefixes, opcode)?,
        // セグメントレジスタの PUSH・POP・LES・LDS、BCD、BOUND、ARPL、セグメントをまたぐ分岐、ENTER、IRET、INT1。
        0x06 | 0x07 | 0x0E | 0x16 | 0x17 | 0x1E | 0x1F | 0x27 | 0x2F | 0x37 | 0x3F | 0x62 | 0x63 | 0x9A
         | 0xC4 | 0xC5 | 0xC8 | 0xCA | 0xCB | 0xCF | 0xD4 | 0xD5 | 0xD6 | 0xEA | 0xF1 => {
            return Err(DecodeError::Unsupported);
        }
        // 接頭辞と 2 バイト命令の先頭は、ここへ来る前に読み終えている。
        0x0F | 0x26 | 0x2E | 0x36 | 0x3E | 0x64..=0x67 | 0xF0 | 0xF2 | 0xF3 => return Err(DecodeError::Invalid),
    })
}
