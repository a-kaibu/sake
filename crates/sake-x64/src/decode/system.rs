//! 0x0F の後の番号の、システムの命令。利用者のコードに許されないものは #GP、定義されていない形と、CPUID で名乗らない拡張の
//! 命令は #UD になる (実機の Intel の CPU で測った分け方)。

use sake_cpu::decode::Cursor;

use crate::inst::{DescriptorQuery, MemRef, Op, SystemDestination, SystemOp, SystemRegister, TableRegister, Trap};
use crate::state::{Reg, Width};

use super::{DecodeError, ModRm, Prefixes, Rm, modrm};

/// 利用者のコードに許されない命令。
const PRIVILEGED: Op = Op::Trap(Trap::Privileged);

/// 命令のレジスタの相手の幅 (REX.W は 0x66 に勝つ)。
const fn width_of(prefixes: &Prefixes) -> Width {
    if prefixes.rex.w {
        Width::W64
    } else if prefixes.narrow {
        Width::W16
    } else {
        Width::W32
    }
}

/// ModRM の r/m を SLDT・STR・SMSW の書く先にする。
const fn destination(modrm: &ModRm) -> SystemDestination {
    match modrm.rm {
        Rm::Reg(number) => SystemDestination::Register(Reg::from_bits(number)),
        Rm::Mem(mem) => SystemDestination::Memory(mem),
    }
}

/// 0x0F 0x00: SLDT・STR・LLDT・LTR・VERR・VERW。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes) -> Result<Op, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
pub(super) fn group6(cur: &mut Cursor<'_>, prefixes: &Prefixes) -> Result<Op, DecodeError> {
    let modrm = modrm(cur, prefixes)?;
    let width = width_of(prefixes);
    let store = |register| Op::System(SystemOp::StoreRegister { register, width, dst: destination(&modrm) });
    let verify = |query| Op::System(SystemOp::Query { query, width, dst: Reg::Rax, selector: modrm.place(prefixes, Width::W16) });
    Ok(match modrm.field {
        0 => store(SystemRegister::LocalTable),
        1 => store(SystemRegister::Task),
        2 | 3 => PRIVILEGED,
        4 => verify(DescriptorQuery::Readable),
        5 => verify(DescriptorQuery::Writable),
        _ => return Err(DecodeError::Invalid),
    })
}

/// 0x0F 0x01: SGDT・SIDT・LGDT・LIDT・SMSW・LMSW・INVLPG と、レジスタの形の番号。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes) -> Result<Op, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
pub(super) fn group7(cur: &mut Cursor<'_>, prefixes: &Prefixes) -> Result<Op, DecodeError> {
    let modrm = modrm(cur, prefixes)?;
    match modrm.rm {
        Rm::Mem(mem) => group7_memory(&modrm, mem),
        // SMSW・LMSW (reg の欄 4 と 6) と SWAPGS (F8) の他は、拡張の命令 (VMCALL・MONITOR・XGETBV・RDTSCP など)。
        Rm::Reg(low) => Ok(match (modrm.field, low) {
            (4, _) => {
                let width = width_of(prefixes);
                Op::System(SystemOp::StoreRegister { register: SystemRegister::MachineStatus, width, dst: destination(&modrm) })
            }
            (6, _) | (7, 0 | 8) => PRIVILEGED,
            _ => return Err(DecodeError::Invalid),
        }),
    }
}

/// 0x0F 0x01 のメモリの形。
fn group7_memory(modrm: &ModRm, mem: MemRef) -> Result<Op, DecodeError> {
    let table = |table| Op::System(SystemOp::StoreTable { table, dst: mem });
    Ok(match modrm.field {
        0 => table(TableRegister::Global),
        1 => table(TableRegister::Interrupt),
        4 => Op::System(SystemOp::StoreRegister { register: SystemRegister::MachineStatus, width: Width::W16, dst: SystemDestination::Memory(mem) }),
        2 | 3 | 6 | 7 => PRIVILEGED,
        _ => return Err(DecodeError::Invalid),
    })
}

/// 0x0F 0x02・0x03: LAR と LSL。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, u8) -> Result<Op, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
pub(super) fn access_or_limit(cur: &mut Cursor<'_>, prefixes: &Prefixes, opcode: u8) -> Result<Op, DecodeError> {
    let modrm = modrm(cur, prefixes)?;
    let query = if opcode == 0x02 { DescriptorQuery::Access } else { DescriptorQuery::Limit };
    let width = width_of(prefixes);
    Ok(Op::System(SystemOp::Query { query, width, dst: Reg::from_bits(modrm.reg), selector: modrm.place(prefixes, Width::W16) }))
}

/// 0x0F 0x20 から 0x23: 制御レジスタとデバッグレジスタの MOV。CPU は mod の欄に依らず r/m をレジスタと読むので、
/// ModRM の後に何も続かない。CR0・CR2・CR3・CR4・CR8 と DR0 から DR7 は #GP、他の番号は #UD。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, u8) -> Result<Op, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
pub(super) fn control_move(cur: &mut Cursor<'_>, prefixes: &Prefixes, opcode: u8) -> Result<Op, DecodeError> {
    let byte = cur.u8()?;
    let number = (byte >> 3) & 7 | prefixes.rex.r;
    let exists = if opcode & 1 == 0 { matches!(number, 0 | 2 | 3 | 4 | 8) } else { number < 8 };
    if exists { Ok(PRIVILEGED) } else { Err(DecodeError::Invalid) }
}

/// 接頭辞 `prefixes` の付いた SGDT・SIDT・SLDT・STR・SMSW を、Linux が #GP の中で解読して肩代わりできる形でなければ、
/// #GP のままにする。カーネルの解読器は、REX を番号の直前の一つだけ読み、違う接頭辞は 4 種類まで覚え、メモリの形では覚えた中の
/// セグメントの接頭辞が二つあると断る (Linux 6.18 で測った)。7.0 はセグメントの接頭辞を数える繰り返しが壊れていて
/// (CVE-2026-99186)、FS と GS の基底を無視し、CS の接頭辞で戻らなくなる。sake は直った Linux に合わせる。
pub(super) fn emulated(prefixes: &[u8], op: Op) -> Op {
    let memory = if let Op::System(SystemOp::StoreTable { .. }) = op {
        true
    } else if let Op::System(SystemOp::StoreRegister { dst, .. }) = op {
        matches!(dst, SystemDestination::Memory(_))
    } else {
        return op;
    };
    match remembered(prefixes) {
        Some(kept) if !memory || segments(kept) <= 1 => op,
        _ => PRIVILEGED,
    }
}

/// カーネルの解読器が覚える 4 つの接頭辞の欄 (空きは 0)。読めない並びは `None`。
///
/// 覚える欄は違う接頭辞を現れた順に並べ、最後に読んだ接頭辞を 4 番目に置き直す。4 番目が空きなら置き直す元も残るので、
/// 3 種類の並びの最後のセグメントの接頭辞は二つに数えられる。
fn remembered(prefixes: &[u8]) -> Option<[u8; 4]> {
    let legacy = match prefixes.split_last() {
        Some((0x40..=0x4F, rest)) => rest,
        Some(_) | None => prefixes,
    };
    let mut kept = [0u8; 4];
    for byte in legacy {
        if matches!(byte, 0x40..=0x4F) {
            return None;
        }
        if !kept.contains(byte) {
            *kept.iter_mut().find(|slot| **slot == 0)? = *byte;
        }
    }
    let [first, second, third, fourth] = kept;
    let Some(&last) = legacy.last() else { return Some(kept) };
    if last == fourth {
        return Some(kept);
    }
    let [first, second, third] = [first, second, third].map(|byte| if byte == last && fourth != 0 { fourth } else { byte });
    Some([first, second, third, last])
}

/// 欄の先頭から空きまでにある、セグメントの接頭辞の数。
fn segments(kept: [u8; 4]) -> u8 {
    let mut count = 0u8;
    for byte in kept {
        if byte == 0 {
            break;
        }
        if matches!(byte, 0x26 | 0x2E | 0x36 | 0x3E | 0x64 | 0x65) {
            count = count.saturating_add(1);
        }
    }
    count
}
