//! 0x0F で始まる 2 バイトの命令の番号の続き。

use sake_isa::Sign;

use crate::alu::Cond;
use crate::inst::{BitIndex, BitOp, Count, Op, Place, Rep, Trap};
use crate::state::{Reg, RegRef, Width};

use super::{Cursor, DecodeError, Prefixes, modrm, near_target};

/// 0x0F で始まる 2 バイトの番号の命令の意味。分岐先は `eip` と命令の終わりから決める。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, eip: u32) -> Result<Op, DecodeError>[#ok]
    ensures cur: Cursor[len, #out], at <= out, ok => at < out)]
pub(super) fn two_byte(cur: &mut Cursor<'_>, prefixes: &Prefixes, eip: u32) -> Result<Op, DecodeError> {
    let wide = prefixes.wide();
    let opcode = cur.u8()?;
    if let Some(op) = super::sse::sse(cur, prefixes, opcode)? {
        return Ok(op);
    }
    // F2・F3 つきの他の 2 バイト命令は別の命令 (POPCNT、SSE3 以降) を表す。BSF・BSR の F3 は、CPUID が TZCNT・LZCNT を持つと
    // 言わない CPU では無視される (コンパイラは、どの CPU でも同じ答えになる所で BSF をこの形で書く)。
    // F3 0F 1E は ENDBR32 と RDSSP で、CET の無い CPU では何もしない (配布されている Linux のライブラリは関数の頭に置く)。
    if prefixes.rep != Rep::None && !matches!(opcode, 0xBC | 0xBD) && !(opcode == 0x1E && prefixes.rep == Rep::Rep) {
        return Err(DecodeError::Unsupported);
    }
    Ok(match opcode {
        0x0B => Op::Trap(Trap::InvalidOpcode),
        0xA2 => Op::Cpuid,
        0x31 => Op::Rdtsc,
        0x1E if prefixes.rep == Rep::Rep => {
            let (_, rm) = modrm(cur, prefixes)?;
            let _ = rm.place(wide);
            Op::Nop
        }
        0x1F => {
            let (_, rm) = modrm(cur, prefixes)?;
            let _ = rm.place(wide);
            Op::Nop
        }
        0x40..=0x4F => {
            let (reg, rm) = modrm(cur, prefixes)?;
            Op::Cmov { cond: Cond::from_bits(opcode), width: wide, dst: RegRef::from_bits(wide, reg), src: rm.place(wide) }
        }
        0x80..=0x8F => {
            Op::Jcc { cond: Cond::from_bits(opcode), target: near_target(cur, prefixes, eip)? }
        }
        0x90..=0x9F => {
            let (_, rm) = modrm(cur, prefixes)?;
            Op::Setcc { cond: Cond::from_bits(opcode), dst: rm.place(Width::W8) }
        }
        0xA3 | 0xAB | 0xB3 | 0xBB => {
            let op = match opcode {
                0xA3 => BitOp::Test,
                0xAB => BitOp::Set,
                0xB3 => BitOp::Reset,
                _ => BitOp::Complement,
            };
            let (reg, rm) = modrm(cur, prefixes)?;
            Op::Bit { op, width: wide, base: rm.place(wide), index: BitIndex::Reg(RegRef::from_bits(wide, reg)) }
        }
        0xBA => {
            let (reg, rm) = modrm(cur, prefixes)?;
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
            let (reg, rm) = modrm(cur, prefixes)?;
            let count = if opcode & 1 == 0 { Count::Imm(cur.u8()?) } else { Count::Cl };
            let src = RegRef::from_bits(wide, reg);
            Op::DoubleShift { left: opcode < 0xA8, width: wide, dst: rm.place(wide), src, count }
        }
        0xAF => {
            let (reg, rm) = modrm(cur, prefixes)?;
            Op::Imul { width: wide, dst: RegRef::from_bits(wide, reg), a: rm.place(wide), b: None }
        }
        0xB0 | 0xB1 => {
            let width = prefixes.width(opcode);
            let (reg, rm) = modrm(cur, prefixes)?;
            Op::Cmpxchg { width, dst: rm.place(width), src: RegRef::from_bits(width, reg) }
        }
        0xB6 | 0xB7 | 0xBE | 0xBF => {
            let from = prefixes.width(opcode);
            let from = if from == Width::W8 { Width::W8 } else { Width::W16 };
            let (reg, rm) = modrm(cur, prefixes)?;
            Op::MovExtend {
                sign: Sign::from_unsigned_bit(opcode < 0xBE),
                width: wide,
                from,
                dst: RegRef::from_bits(wide, reg),
                src: rm.place(from),
            }
        }
        0xBC | 0xBD => {
            let (reg, rm) = modrm(cur, prefixes)?;
            Op::BitScan { reverse: opcode == 0xBD, width: wide, dst: RegRef::from_bits(wide, reg), src: rm.place(wide) }
        }
        0xC0 | 0xC1 => {
            let width = prefixes.width(opcode);
            let (reg, rm) = modrm(cur, prefixes)?;
            Op::Xadd { width, dst: rm.place(width), src: RegRef::from_bits(width, reg) }
        }
        // 0F C7 /1 は 64 ビットの場所だけを取る (0x66 は意味を変えない)。他の番号は別の命令 (RDRAND・RDSEED・VMX など)。
        0xC7 => {
            let (reg, rm) = modrm(cur, prefixes)?;
            match (reg, rm.place(wide)) {
                (1, Place::Mem(mem)) => Op::Cmpxchg8b { mem },
                (1, Place::Reg(_)) => return Err(DecodeError::Invalid),
                _ => return Err(DecodeError::Unsupported),
            }
        }
        0xC8..=0xCF => {
            prefixes.only_wide()?;
            Op::Bswap { reg: Reg::from_bits(opcode) }
        }
        0x00..=0x0A
        | 0x0C..=0x1E
        | 0x20..=0x3F
        | 0x50..=0x7F
        | 0xA0
        | 0xA1
        | 0xA6..=0xAA
        | 0xAE
        | 0xB2
        | 0xB4
        | 0xB5
        | 0xB8
        | 0xB9
        | 0xC2..=0xC6
        | 0xD0..=0xFF => return Err(DecodeError::Unsupported),
    })
}
