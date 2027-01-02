//! 1 バイトの命令の番号 (0x0F 以外) の続き。

use sake_isa::Sign;
use sake_cpu::alu::{Cond, Shift};
use sake_cpu::decode::{Cursor, x87};
use sake_cpu::segmented::SegReg;
use sake_cpu::inst::x87::{Layout, X87};

use crate::inst::{AddrSize, Alu, Base, Branch, Count, FarOp, FlagOp, LoopKind, MemRef, MulDiv, Op, Place, Rep, SelectorMove, Stack, StrOp, Target, Trap, Unary, Value};
use crate::state::{Reg, RegRef, Width};

use super::{DecodeError, Prefixes, Rm, imm, imm8, imm32, imm64, modrm, relative};

/// 累算器。
const ACC: RegRef = RegRef::Low(Reg::Rax);

/// 番号 `opcode` の命令を最後まで読み進め、その作用を返す。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, opcode: u8, rip: u64) -> Result<Op, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
pub(super) fn one_byte(cur: &mut Cursor<'_>, prefixes: &Prefixes, opcode: u8, rip: u64) -> Result<Op, DecodeError> {
    let seg = prefixes.seg;
    let wide = prefixes.wide();
    let width = prefixes.width(opcode);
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
            match opcode & 7 {
                0 | 1 => {
                    let modrm = modrm(cur, prefixes)?;
                    Op::Alu { op, width, dst: modrm.place(prefixes, width), src: Value::Place(Place::Reg(prefixes.reg(width, modrm.reg))) }
                }
                2 | 3 => {
                    let modrm = modrm(cur, prefixes)?;
                    Op::Alu { op, width, dst: Place::Reg(prefixes.reg(width, modrm.reg)), src: Value::Place(modrm.place(prefixes, width)) }
                }
                _ => Op::Alu { op, width, dst: Place::Reg(ACC), src: Value::Imm(imm(cur, width)?) },
            }
        }
        0x50..=0x57 => Op::Stack(Stack::Push { width: prefixes.stack(), src: Value::Place(Place::Reg(RegRef::Low(Reg::from_bits(prefixes.low(opcode))))) }),
        0x58..=0x5F => Op::Stack(Stack::Pop { width: prefixes.stack(), dst: Place::Reg(RegRef::Low(Reg::from_bits(prefixes.low(opcode)))) }),
        // MOVSXD。REX.W が無ければ、広げずに同じ幅を移す。
        0x63 => {
            let modrm = modrm(cur, prefixes)?;
            let from = if wide == Width::W16 { Width::W16 } else { Width::W32 };
            Op::MovExtend { sign: Sign::Signed, width: wide, from, dst: modrm.full(), src: modrm.place(prefixes, from) }
        }
        0x68 => Op::Stack(Stack::Push { width: prefixes.stack(), src: Value::Imm(imm(cur, prefixes.stack())?) }),
        0x6A => Op::Stack(Stack::Push { width: prefixes.stack(), src: Value::Imm(imm8(cur)?) }),
        0x69 | 0x6B => {
            let modrm = modrm(cur, prefixes)?;
            let b = if opcode == 0x69 { imm(cur, wide)? } else { imm8(cur)? };
            Op::Imul { width: wide, dst: modrm.full(), a: modrm.place(prefixes, wide), b: Some(b) }
        }
        0x70..=0x7F => {
            let offset = imm8(cur)?;
            Op::Branch(Branch::Jcc { cond: Cond::from_bits(opcode), target: relative(cur, rip, offset) })
        }
        0x80 | 0x81 | 0x83 => {
            let modrm = modrm(cur, prefixes)?;
            let value = if opcode == 0x81 { imm(cur, width)? } else { imm8(cur)? };
            Op::Alu { op: Alu::from_bits(modrm.field), width, dst: modrm.place(prefixes, width), src: Value::Imm(value) }
        }
        0x84 | 0x85 => {
            let modrm = modrm(cur, prefixes)?;
            Op::Test { width, a: modrm.place(prefixes, width), b: Value::Place(Place::Reg(prefixes.reg(width, modrm.reg))) }
        }
        0x86 | 0x87 => {
            let modrm = modrm(cur, prefixes)?;
            Op::Xchg { width, a: modrm.place(prefixes, width), b: prefixes.reg(width, modrm.reg) }
        }
        0x88 | 0x89 => {
            let modrm = modrm(cur, prefixes)?;
            Op::Mov { width, dst: modrm.place(prefixes, width), src: Value::Place(Place::Reg(prefixes.reg(width, modrm.reg))) }
        }
        0x8A | 0x8B => {
            let modrm = modrm(cur, prefixes)?;
            Op::Mov { width, dst: Place::Reg(prefixes.reg(width, modrm.reg)), src: Value::Place(modrm.place(prefixes, width)) }
        }
        // セグメントレジスタの番号は ModRM の reg の欄 (REX.R は働かない)。6 と 7 は無く、CS は書けない (#UD)。
        0x8C => {
            let modrm = modrm(cur, prefixes)?;
            let src = SegReg::from_bits(modrm.field).ok_or(DecodeError::Invalid)?;
            Op::Selector(SelectorMove::Store { width: wide, dst: modrm.place(prefixes, wide), src })
        }
        0x8E => {
            let modrm = modrm(cur, prefixes)?;
            match SegReg::from_bits(modrm.field) {
                Some(dst @ (SegReg::Es | SegReg::Ss | SegReg::Ds | SegReg::Fs | SegReg::Gs)) => Op::Selector(SelectorMove::Load { dst, src: modrm.place(prefixes, Width::W16) }),
                Some(SegReg::Cs) | None => return Err(DecodeError::Invalid),
            }
        }
        0xC8 => {
            let size = cur.u16()?;
            Op::Stack(Stack::Enter { width: prefixes.stack(), size, level: cur.u8()? % 32 })
        }
        0x8D => {
            let modrm = modrm(cur, prefixes)?;
            Op::Lea { width: wide, dst: modrm.full(), mem: modrm.memory()? }
        }
        0x8F => {
            // 続くバイトの下 5 ビットが 8 以上なら、AMD の XOP の接頭辞 (POP の ModRM の reg は 0 で、下 5 ビットは 8 未満)。
            // #UD になるかは CPU の機能で決まるので、扱わない命令とする (iced-x86 との突き合わせ tests/iced.rs)。
            if cur.peek()? & 0x1F >= 8 {
                return Err(DecodeError::Unsupported);
            }
            let modrm = modrm(cur, prefixes)?;
            if modrm.field != 0 {
                return Err(DecodeError::Invalid);
            }
            Op::Stack(Stack::Pop { width: prefixes.stack(), dst: modrm.place(prefixes, prefixes.stack()) })
        }
        // 90 は NOP、F3 つきは REX.B があっても PAUSE。F3 が無く REX.B があれば R8 との交換。
        0x90 if prefixes.rex.b == 0 || prefixes.rep == Rep::Rep => Op::Nop,
        0x90..=0x97 => Op::Xchg { width: wide, a: Place::Reg(ACC), b: RegRef::Low(Reg::from_bits(prefixes.low(opcode))) },
        0x98 => Op::Extend { width: wide },
        0x99 => Op::SignSplit { width: wide },
        0x9C => Op::Stack(Stack::Pushf { width: prefixes.stack() }),
        0x9D => Op::Stack(Stack::Popf { width: prefixes.stack() }),
        0x9E => Op::Sahf,
        0x9F => Op::Lahf,
        0xA0..=0xA3 => {
            // 番地はそのままの 64 ビット (0x67 があれば 32 ビット)。
            let disp = match prefixes.addr {
                AddrSize::A64 => imm64(cur)?,
                AddrSize::A32 => u64::from(cur.u32()?),
            };
            let mem = Place::Mem(MemRef { seg, base: Base::None, index: None, disp, addr: prefixes.addr });
            if opcode < 0xA2 {
                Op::Mov { width, dst: Place::Reg(ACC), src: Value::Place(mem) }
            } else {
                Op::Mov { width, dst: mem, src: Value::Place(Place::Reg(ACC)) }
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
            Op::Str { op, width, rep: prefixes.rep, seg, addr: prefixes.addr }
        }
        0xA8 | 0xA9 => Op::Test { width, a: Place::Reg(ACC), b: Value::Imm(imm(cur, width)?) },
        0xB0..=0xB7 => Op::Mov { width: Width::W8, dst: Place::Reg(prefixes.reg(Width::W8, prefixes.low(opcode))), src: Value::Imm(imm8(cur)?) },
        0xB8..=0xBF => {
            // 64 ビットの即値を持つのはこの命令だけ。
            let value = if wide == Width::W64 { imm64(cur)? } else { imm(cur, wide)? };
            Op::Mov { width: wide, dst: Place::Reg(RegRef::Low(Reg::from_bits(prefixes.low(opcode)))), src: Value::Imm(value) }
        }
        0xC0 | 0xC1 | 0xD0..=0xD3 => {
            let modrm = modrm(cur, prefixes)?;
            let count = match opcode {
                0xC0 | 0xC1 => Count::Imm(cur.u8()?),
                0xD0 | 0xD1 => Count::Imm(1),
                _ => Count::Cl,
            };
            Op::Shift { op: Shift::from_bits(modrm.field), width, dst: modrm.place(prefixes, width), count }
        }
        0xC2 => Op::Branch(Branch::Ret { pop: cur.u16()? }),
        0xC3 => Op::Branch(Branch::Ret { pop: 0 }),
        0xC6 | 0xC7 => {
            let modrm = modrm(cur, prefixes)?;
            // C6 F8 (XABORT) と C7 F8 (XBEGIN) は RTM の命令で、#UD になるかは CPU の機能で決まる。
            if modrm.field == 7 && matches!(modrm.rm, Rm::Reg(0 | 8)) {
                return Err(DecodeError::Unsupported);
            }
            // CPU は即値まで読んでから種類を調べる (15 バイトを超える列は #UD でなく #GP になる)。
            let value = imm(cur, width)?;
            if modrm.field != 0 {
                return Err(DecodeError::Invalid);
            }
            Op::Mov { width, dst: modrm.place(prefixes, width), src: Value::Imm(value) }
        }
        0xC9 => Op::Stack(Stack::Leave { width: prefixes.stack() }),
        0xCC => Op::Trap(Trap::Breakpoint),
        0xF1 => Op::Trap(Trap::Int1),
        0xCD => Op::Trap(Trap::Interrupt(cur.u8()?)),
        0xD7 => Op::Xlat { seg, addr: prefixes.addr },
        // 近い分岐の幅は常に 64 ビットで、0x66 は働かない (Intel の CPU。変位も 32 ビットのまま)。
        0xE0..=0xE3 => {
            let kind = match opcode {
                0xE0 => LoopKind::Loopne,
                0xE1 => LoopKind::Loope,
                0xE2 => LoopKind::Loop,
                _ => LoopKind::Jecxz,
            };
            let offset = imm8(cur)?;
            Op::Branch(Branch::Loop { kind, target: relative(cur, rip, offset), addr: prefixes.addr })
        }
        0xE8 => {
            let offset = imm32(cur)?;
            Op::Branch(Branch::Call { target: Target::Direct(relative(cur, rip, offset)) })
        }
        0xE9 | 0xEB => {
            let offset = if opcode == 0xE9 { imm32(cur)? } else { imm8(cur)? };
            Op::Branch(Branch::Jmp { target: Target::Direct(relative(cur, rip, offset)) })
        }
        // 入出力、HLT、CLI、STI は利用者のコードには許されない。即値の口の番号 (E4..E7) も命令の一部で、長さに数える。
        0xE4..=0xE7 => {
            cur.u8()?;
            Op::Trap(Trap::Privileged)
        }
        0x6C..=0x6F | 0xEC..=0xEF | 0xF4 | 0xFA | 0xFB => Op::Trap(Trap::Privileged),
        0xF5 => Op::Flag(FlagOp::Cmc),
        0x9B => Op::X87 { op: X87::Wait, mem: None },
        0xD8..=0xDF => {
            let modrm = modrm(cur, prefixes)?;
            // REX.W は 0x66 に勝つ。
            let layout = if prefixes.narrow && !prefixes.rex.w { Layout::Bits16 } else { Layout::Bits32 };
            match modrm.rm {
                Rm::Mem(mem) => Op::X87 { op: x87::memory(opcode, modrm.field, sake_cpu::inst::MemRef::absolute(0), layout)?, mem: Some(mem) },
                Rm::Reg(bits) => Op::X87 { op: x87::register(opcode, modrm.field, bits % 8)?, mem: None },
            }
        }
        0xF6 | 0xF7 => {
            let modrm = modrm(cur, prefixes)?;
            let place = modrm.place(prefixes, width);
            match modrm.field {
                0 | 1 => Op::Test { width, a: place, b: Value::Imm(imm(cur, width)?) },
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
            let modrm = modrm(cur, prefixes)?;
            match (opcode, modrm.field) {
                (_, 0) => Op::Unary { op: Unary::Inc, width, dst: modrm.place(prefixes, width) },
                (_, 1) => Op::Unary { op: Unary::Dec, width, dst: modrm.place(prefixes, width) },
                (0xFF, 2) => Op::Branch(Branch::Call { target: Target::Indirect(modrm.place(prefixes, Width::W64)) }),
                (0xFF, 4) => Op::Branch(Branch::Jmp { target: Target::Indirect(modrm.place(prefixes, Width::W64)) }),
                (0xFF, 6) => Op::Stack(Stack::Push { width: prefixes.stack(), src: Value::Place(modrm.place(prefixes, prefixes.stack())) }),
                // セグメントをまたぐ呼び出しと分岐はメモリの形だけがある。
                (0xFF, 3) => Op::Far(FarOp::Call { width, src: modrm.memory()? }),
                (0xFF, 5) => Op::Far(FarOp::Jump { width, src: modrm.memory()? }),
                _ => return Err(DecodeError::Invalid),
            }
        }
        // 64 ビットモードには無い命令 (セグメントレジスタの PUSH・POP、BCD、PUSHA・POPA、INTO、直に書いた遠い分岐)。
        0x06 | 0x07 | 0x0E | 0x16 | 0x17 | 0x1E | 0x1F | 0x27 | 0x2F | 0x37 | 0x3F | 0x60 | 0x61 | 0x82 | 0x9A | 0xCE | 0xD4 | 0xD5 | 0xD6 | 0xEA => {
            return Err(DecodeError::Invalid);
        }
        // EVEX の接頭辞、遠い復帰、IRET。
        0xCA => Op::Far(FarOp::Return { release: cur.u16()?, width: prefixes.wide() }),
        0xCB => Op::Far(FarOp::Return { release: 0, width: prefixes.wide() }),
        0xCF => Op::Far(FarOp::InterruptReturn { width: prefixes.wide() }),
        0x62 => return Err(DecodeError::Unsupported),
        // 接頭辞と 2 バイト命令の先頭は、ここへ来る前に読み終えている。
        0x0F | 0x26 | 0x2E | 0x36 | 0x3E | 0x40..=0x4F | 0x64..=0x67 | 0xC4 | 0xC5 | 0xF0 | 0xF2 | 0xF3 => return Err(DecodeError::Invalid),
    })
}
