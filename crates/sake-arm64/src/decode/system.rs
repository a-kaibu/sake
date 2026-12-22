//! システムの命令の解読: 知らせ・壁・システムレジスタ・キャッシュの操作。
//!
//! EL0 で使えるものだけを受け取る。DAIF・性能の計数・物理の時計のように OS が EL0 に許すか選べるものは、
//! 許さない (Linux と Windows の既定)。EL1 の識別のレジスタを読む命令も未定義の例外になり、OS が例外の処理で
//! 値を渡すかを決める。

use super::reg;
use crate::bits::{field, flag};
use crate::inst::{Barrier, DataCache, Hint, Inst, System, SystemRegister, WritableRegister};
use crate::state::Gpr;

/// システムの命令 (上の 8 ビットが 0xD5)。
///
/// # 契約
/// - 拒む: この CPU に無いか、EL0 で使えない命令なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Inst>)]
pub(super) const fn decode(word: u32) -> Option<Inst> {
    let rt = reg(word, 0);
    let read = flag(word, 21);
    // op1・CRn・CRm・op2。op0 と読み書きの向きは腕で分ける。
    let name = (field(word, 16, 3), field(word, 12, 4), field(word, 8, 4), field(word, 5, 3));
    let system = match (field(word, 22, 2), read, field(word, 19, 2)) {
        (0, false, 0) => match rt {
            Gpr::Zero => without_register(name),
            Gpr::X(_) | Gpr::Sp => None,
        },
        (0, false, 1) => cache(name, rt),
        (0, true, 3) => match readable(name) {
            Some(reg) => Some(System::Read { rt, reg }),
            None => None,
        },
        (0, false, 3) => match name {
            (3, 4, 2, 0) => Some(System::Write { rt, reg: WritableRegister::Nzcv }),
            (3, 4, 4, 0) => Some(System::Write { rt, reg: WritableRegister::FloatControl }),
            (3, 4, 4, 1) => Some(System::Write { rt, reg: WritableRegister::FloatStatus }),
            (3, 13, 0, 2) => Some(System::Write { rt, reg: WritableRegister::Tpidr }),
            _ => None,
        },
        _ => None,
    };
    match system {
        Some(system) => Some(Inst::System(system)),
        None => None,
    }
}

/// レジスタを使わないシステムの命令: 知らせと壁。
///
/// # 契約
/// - 拒む: この CPU に無いか、EL0 で使えない命令なら `None`
/// - 後: `name` (op1・CRn・CRm・op2) の命令
///
/// 篩型で絞らない: 欄の値の組で、どの値も受け取る
#[flux_rs::spec(fn((u32, u32, u32, u32)) -> Option<System>)]
const fn without_register(name: (u32, u32, u32, u32)) -> Option<System> {
    match name {
        (3, 2, 0, 1) => Some(System::Hint(Hint::Yield)),
        (3, 2, 0, 2) => Some(System::Hint(Hint::WaitForEvent)),
        (3, 2, 0, 3) => Some(System::Hint(Hint::WaitForInterrupt)),
        (3, 2, 0, 4) => Some(System::Hint(Hint::SendEvent)),
        (3, 2, 0, 5) => Some(System::Hint(Hint::SendEventLocal)),
        (3, 2, _, _) => Some(System::Hint(Hint::Nop)),
        (3, 3, _, 2) => Some(System::ClearExclusive),
        (3, 3, _, 4) => Some(System::Barrier(Barrier::Synchronization)),
        (3, 3, _, 5) => Some(System::Barrier(Barrier::Memory)),
        (3, 3, _, 6) => Some(System::Barrier(Barrier::Instruction)),
        _ => None,
    }
}

/// 番地を受け取るキャッシュの操作。
///
/// # 契約
/// - 拒む: この CPU に無いか、EL0 で使えない操作なら `None`
/// - 後: `name` (op1・CRn・CRm・op2) の操作
///
/// 篩型で絞らない: 欄の値の組で、どの値も受け取る
#[flux_rs::spec(fn((u32, u32, u32, u32), Gpr) -> Option<System>)]
const fn cache(name: (u32, u32, u32, u32), rt: Gpr) -> Option<System> {
    match name {
        (3, 7, 4, 1) => Some(System::ZeroBlock(rt)),
        (3, 7, 5, 1) => Some(System::InvalidateCode(rt)),
        (3, 7, 10, 1) => Some(System::DataCache { op: DataCache::Clean, rt }),
        (3, 7, 11, 1) => Some(System::DataCache { op: DataCache::CleanForCode, rt }),
        (3, 7, 14, 1) => Some(System::DataCache { op: DataCache::CleanInvalidate, rt }),
        _ => None,
    }
}

/// EL0 で読めるシステムレジスタ。
///
/// # 契約
/// - 拒む: この CPU に無いか、EL0 で読めないレジスタなら `None`
/// - 後: `name` (op1・CRn・CRm・op2) のレジスタ
///
/// 篩型で絞らない: 欄の値の組で、どの値も受け取る
#[flux_rs::spec(fn((u32, u32, u32, u32)) -> Option<SystemRegister>)]
const fn readable(name: (u32, u32, u32, u32)) -> Option<SystemRegister> {
    match name {
        (3, 0, 0, 1) => Some(SystemRegister::CacheType),
        (3, 0, 0, 7) => Some(SystemRegister::ZeroBlock),
        (3, 4, 2, 0) => Some(SystemRegister::Nzcv),
        (3, 4, 4, 0) => Some(SystemRegister::FloatControl),
        (3, 4, 4, 1) => Some(SystemRegister::FloatStatus),
        (3, 13, 0, 2) => Some(SystemRegister::Tpidr),
        (3, 13, 0, 3) => Some(SystemRegister::TpidrRo),
        (3, 14, 0, 0) => Some(SystemRegister::CounterFrequency),
        (3, 14, 0, 2) => Some(SystemRegister::Counter),
        _ => None,
    }
}
