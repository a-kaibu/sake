//! MM レジスタに触れる命令。命令の番号は sake-cpu の解読器で読み、ここでは REX で広がるオペランドだけを決める。

use sake_cpu::decode::sse::Mandatory;
use sake_cpu::decode::{Cursor, Rm as Narrow, mmx};
use sake_cpu::inst::mmx::Mmx;
use sake_cpu::inst::sse::Xmm;
use sake_cpu::inst::{MemRef as NarrowRef, Place};

use crate::inst::{Base, MemRef, Op, Other};
use crate::state::{Reg, XmmReg};

use super::{DecodeError, Prefixes, Rm, modrm};

/// 0x0F に続く番号 `opcode` の、MM レジスタに触れる命令。
///
/// # 契約
/// - 前: `mmx::touches_mm(prefix, opcode)` @caller
/// - 拒む: 読めなければ `TooLong` か `Short`、番号の空きとレジスタとメモリの形が合わなければ `Invalid`
/// - 後: 命令を最後まで読み進め、その作用を返す @test(sake-x64::iced any_bytes_agree_with_iced) @test(random_instructions_match_the_cpu)
/// - 変える: cur
/// - 失敗: 変えうる cur — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, prefix: Mandatory, opcode: u8) -> Result<Op, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
pub(super) fn mmx(cur: &mut Cursor<'_>, prefixes: &Prefixes, prefix: Mandatory, opcode: u8) -> Result<Op, DecodeError> {
    if opcode == mmx::EMMS {
        return Ok(Op::Mmx { op: Mmx::Empty, mem: None, other: None });
    }
    let modrm = modrm(cur, prefixes)?;
    let operand = NarrowRef::absolute(0);
    let (rm, number, mem) = match modrm.rm {
        Rm::Reg(bits) => (Narrow::Reg(bits % 8), bits, None),
        Rm::Mem(mem) => (Narrow::Mem(operand), 0, Some(mem)),
    };
    let op = match (opcode, prefixes.rex.w, rm) {
        // REX.W つきの MOVD は 64 ビットの MOVQ。汎用レジスタの形は、XMM の下の 64 ビットとの移し替え (MOVDQ2Q・MOVQ2DQ) と、
        // メモリの形は番号 0x6F・0x7F の MOVQ と同じ作用をする。
        (0x6E, true, Narrow::Reg(xmm)) => Mmx::FromXmm { mm: modrm.field, xmm },
        (0x7E, true, Narrow::Reg(xmm)) => Mmx::ToXmm { xmm, mm: modrm.field },
        (0x6E | 0x7E, true, Narrow::Mem(_)) => mmx::operands(cur, prefix, opcode | 1, modrm.field, rm, operand)?,
        _ => mmx::operands(cur, prefix, opcode, modrm.field, rm, operand)?,
    };
    let mem = if let Mmx::MaskedStore { .. } = op { Some(MemRef { seg: prefixes.seg, base: Base::Reg(Reg::Rdi), index: None, disp: 0, addr: prefixes.addr }) } else { mem };
    Ok(Op::Mmx { op, mem, other: other(op, opcode, modrm.reg, number) })
}

/// 番号 `opcode` の命令 `op` の、MM でないレジスタの相手。`reg` と `rm` は REX を含む番号。
///
/// # 契約
/// - 拒む: MM レジスタとメモリだけに触れる形なら `None`
/// - 後: 汎用レジスタか XMM に触れる形なら、そのレジスタ @test(random_instructions_match_the_cpu)
///
/// 篩型で絞らない: 番号は全ての値を受け付け、レジスタを選ぶ側が剰余で取る
#[flux_rs::spec(fn(Mmx, u8, u8, u8) -> Option<Other>)]
const fn other(op: Mmx, opcode: u8, reg: u8, rm: u8) -> Option<Other> {
    match op {
        Mmx::MoveToMm { src: Place::Reg(_), .. } | Mmx::InsertWord { src: Place::Reg(_), .. } | Mmx::MoveFromMm { dst: Place::Reg(_), .. } => Some(Other::Gpr(Reg::from_bits(rm))),
        Mmx::MoveMask { .. } | Mmx::ExtractWord { .. } => Some(Other::Gpr(Reg::from_bits(reg))),
        // 番号 0x6E・0x7E の相手は汎用レジスタ。
        Mmx::FromXmm { .. } => Some(if opcode == 0x6E { Other::Gpr(Reg::from_bits(rm)) } else { Other::Xmm(XmmReg::from_bits(rm)) }),
        Mmx::ToXmm { .. } => Some(if opcode == 0x7E { Other::Gpr(Reg::from_bits(rm)) } else { Other::Xmm(XmmReg::from_bits(reg)) }),
        Mmx::ToInts { src: Xmm::Reg(_), .. } => Some(Other::Xmm(XmmReg::from_bits(rm))),
        Mmx::FromInts { .. } => Some(Other::Xmm(XmmReg::from_bits(reg))),
        Mmx::MoveToMm { src: Place::Mem(_), .. }
        | Mmx::InsertWord { src: Place::Mem(_), .. }
        | Mmx::MoveFromMm { dst: Place::Mem(_), .. }
        | Mmx::ToInts { src: Xmm::Mem(_), .. }
        | Mmx::Move { .. }
        | Mmx::Int { .. }
        | Mmx::Bits { .. }
        | Mmx::Mix { .. }
        | Mmx::Shift { .. }
        | Mmx::Shuffle { .. }
        | Mmx::MaskedStore { .. }
        | Mmx::Empty => None,
    }
}
