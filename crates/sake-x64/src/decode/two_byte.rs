//! 0x0F で始まる 2 バイトの命令の番号の続き。

use sake_cpu::alu::Cond;
use sake_cpu::decode::Cursor;
use sake_cpu::decode::mmx::touches_mm;
use sake_cpu::decode::sse::Mandatory;

use sake_cpu::segmented::SegReg;
use crate::inst::Stack;
use crate::inst::{BitIndex, BitOp, Branch, Count, Op, Place, Rep, Trap, Value};
use crate::state::{Reg, Width};

use super::mmx::{mmx, ssse3};
use super::sse::sse;
use super::three_byte::escaped;
use super::{DecodeError, Prefixes, Rm, imm32, modrm, relative};

/// 0x0F に続く番号の命令を最後まで読み進め、その作用を返す。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, rip: u64) -> Result<Op, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
pub(super) fn two_byte(cur: &mut Cursor<'_>, prefixes: &Prefixes, rip: u64) -> Result<Op, DecodeError> {
    let wide = prefixes.wide();
    let opcode = cur.u8()?;
    let width = prefixes.width(opcode);
    let prefix = Mandatory::of(prefixes.rep, prefixes.narrow);
    if touches_mm(prefix, opcode) {
        return mmx(cur, prefixes, prefix, opcode);
    }
    Ok(match opcode {
        0x05 => Op::Syscall,
        0x0B => Op::Trap(Trap::InvalidOpcode),
        // 先読み (PREFETCHW、PREFETCHh) と、何もしないと決まった番号 (19 から 1F。F3 0F 1E FA は ENDBR64)。
        0x0D | 0x18..=0x1F => {
            let modrm = modrm(cur, prefixes)?;
            if opcode == 0x0D && matches!(modrm.rm, Rm::Reg(_)) {
                return Err(DecodeError::Unsupported);
            }
            Op::Nop
        }
        0x31 => Op::Rdtsc,
        0x40..=0x4F => {
            let modrm = modrm(cur, prefixes)?;
            Op::Cmov { cond: Cond::from_bits(opcode), width: wide, dst: modrm.full(), src: modrm.place(prefixes, wide) }
        }
        0x80..=0x8F => {
            let offset = imm32(cur)?;
            Op::Branch(Branch::Jcc { cond: Cond::from_bits(opcode), target: relative(cur, rip, offset) })
        }
        0x90..=0x9F => {
            let modrm = modrm(cur, prefixes)?;
            Op::Setcc { cond: Cond::from_bits(opcode), dst: modrm.place(prefixes, Width::W8) }
        }
        0xA2 => Op::Cpuid,
        0xA3 | 0xAB | 0xB3 | 0xBB => {
            let op = match opcode {
                0xA3 => BitOp::Test,
                0xAB => BitOp::Set,
                0xB3 => BitOp::Reset,
                _ => BitOp::Complement,
            };
            let modrm = modrm(cur, prefixes)?;
            Op::Bit { op, width: wide, base: modrm.place(prefixes, wide), index: BitIndex::Reg(prefixes.reg(wide, modrm.reg)) }
        }
        0xBA => {
            let modrm = modrm(cur, prefixes)?;
            let op = match modrm.field {
                4 => BitOp::Test,
                5 => BitOp::Set,
                6 => BitOp::Reset,
                7 => BitOp::Complement,
                _ => return Err(DecodeError::Invalid),
            };
            Op::Bit { op, width: wide, base: modrm.place(prefixes, wide), index: BitIndex::Imm(cur.u8()?) }
        }
        0xA4 | 0xA5 | 0xAC | 0xAD => {
            let modrm = modrm(cur, prefixes)?;
            let count = if opcode & 1 == 0 { Count::Imm(cur.u8()?) } else { Count::Cl };
            Op::DoubleShift { left: opcode < 0xA8, width: wide, dst: modrm.place(prefixes, wide), src: modrm.full(), count }
        }
        0x10..=0x17 | 0x28..=0x2F | 0x50..=0x76 | 0x78..=0x7F | 0xAE | 0xC2 | 0xC4..=0xC6 | 0xD0..=0xFE => Op::Sse(sse(cur, prefixes, prefix, opcode)?),
        0x38 | 0x3A if prefix == Mandatory::None => ssse3(cur, prefixes, opcode)?,
        0x38 | 0x3A => Op::Sse(escaped(cur, prefixes, prefix, opcode)?),
        0xAF => {
            let modrm = modrm(cur, prefixes)?;
            Op::Imul { width: wide, dst: modrm.full(), a: modrm.place(prefixes, wide), b: None }
        }
        0xB0 | 0xB1 => {
            let modrm = modrm(cur, prefixes)?;
            Op::Cmpxchg { width, dst: modrm.place(prefixes, width), src: prefixes.reg(width, modrm.reg) }
        }
        0xB6 | 0xB7 | 0xBE | 0xBF => {
            let from = if opcode & 1 == 0 { Width::W8 } else { Width::W16 };
            let modrm = modrm(cur, prefixes)?;
            Op::MovExtend { signed: opcode >= 0xBE, width: wide, from, dst: modrm.full(), src: modrm.place(prefixes, from) }
        }
        0xB8 if prefixes.rep == Rep::Rep => {
            let modrm = modrm(cur, prefixes)?;
            Op::Popcnt { width: wide, dst: modrm.full(), src: modrm.place(prefixes, wide) }
        }
        // F3 つきは、CPUID で BMI1・LZCNT を名乗る CPU では TZCNT・LZCNT になる。sake は名乗らないので、F3 は働かない。
        0xBC | 0xBD => {
            let modrm = modrm(cur, prefixes)?;
            Op::BitScan { reverse: opcode == 0xBD, width: wide, dst: modrm.full(), src: modrm.place(prefixes, wide) }
        }
        0xC0 | 0xC1 => {
            let modrm = modrm(cur, prefixes)?;
            Op::Xadd { width, dst: modrm.place(prefixes, width), src: prefixes.reg(width, modrm.reg) }
        }
        // MOVNTI。0x66・F2・F3 つきは定義されていない。
        0xC3 => {
            let modrm = modrm(cur, prefixes)?;
            let mem = modrm.memory()?;
            if prefixes.narrow || prefixes.rep != Rep::None {
                return Err(DecodeError::Invalid);
            }
            Op::Mov { width: wide, dst: Place::Mem(mem), src: Value::Place(Place::Reg(prefixes.reg(wide, modrm.reg))) }
        }
        0xC7 => {
            let modrm = modrm(cur, prefixes)?;
            match (modrm.field, modrm.rm) {
                (1, Rm::Mem(mem)) => Op::CmpxchgPair { half: if wide == Width::W64 { Width::W64 } else { Width::W32 }, mem },
                _ => return Err(DecodeError::Unsupported),
            }
        }
        0xA0 => Op::Stack(Stack::PushSelector { width: prefixes.stack(), src: SegReg::Fs }),
        0xA1 => Op::Stack(Stack::PopSelector { width: prefixes.stack(), dst: SegReg::Fs }),
        0xA8 => Op::Stack(Stack::PushSelector { width: prefixes.stack(), src: SegReg::Gs }),
        0xA9 => Op::Stack(Stack::PopSelector { width: prefixes.stack(), dst: SegReg::Gs }),
        // 0x66 つきの BSWAP の結果は定義されていない。
        0xC8..=0xCF => {
            if wide == Width::W16 {
                return Err(DecodeError::Unsupported);
            }
            Op::Bswap { width: wide, reg: Reg::from_bits(prefixes.low(opcode)) }
        }
        0x00..=0x04
        | 0x06..=0x0A
        | 0x0C
        | 0x0E
        | 0x0F
        | 0x20..=0x27
        | 0x30
        | 0x32..=0x3F
        | 0x77
        | 0xA6
        | 0xA7
        | 0xAA
        | 0xB2
        | 0xB4
        | 0xB5
        | 0xB8
        | 0xB9
        | 0xFF => return Err(DecodeError::Unsupported),
    })
}
