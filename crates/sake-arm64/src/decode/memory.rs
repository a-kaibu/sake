//! メモリに触れる命令の解読。

use super::register::extend_kind;
use super::{Refusal, mem_size, reg, reg_or_sp};
use crate::bits::{field, flag, signed_field, wide};
use crate::inst::{Address, AtomicOp, Hint, Inst, MemSize, Memory, Order, Pair, System, Widen, Writeback};
use crate::state::{Gpr, Size};

/// メモリに触れる命令。
///
/// # 契約
/// - 拒む: この CPU に無いか、結果が一つに決まらない組なら `Undefined`、SIMD のレジスタの命令なら `Vector`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Result<Inst, Refusal>)]
pub(super) const fn decode(word: u32) -> Result<Inst, Refusal> {
    let vector = flag(word, 26);
    let memory = match (field(word, 27, 3), field(word, 23, 2)) {
        (0b001, 0 | 1) if !vector => exclusive(word),
        (0b001, _) if vector && structure(word) => return Err(Refusal::Vector),
        (0b011, 0 | 1) if !vector => return literal(word),
        (0b011, 0 | 1) | (0b101, _) if vector && field(word, 30, 2) != 3 => return Err(Refusal::Vector),
        (0b101, _) if !vector => pair(word),
        (0b111, _) if vector && vector_single(word) => return Err(Refusal::Vector),
        (0b111, _) if !vector => return single(word),
        _ => None,
    };
    match memory {
        Some(memory) => Ok(Inst::Memory(memory)),
        None => Err(Refusal::Undefined),
    }
}

/// SIMD の構造体の読み書き (LD1 から LD4、ST1 から ST4、LD1R など) として正しい組か。
///
/// # 契約
/// - 後: Armv8.0-A の命令なら `true`
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> bool)]
const fn structure(word: u32) -> bool {
    let (post, load) = (flag(word, 23), flag(word, 22));
    if flag(word, 31) || (!post && field(word, 16, 5) != 0) {
        return false;
    }
    if !flag(word, 24) {
        // 続く要素の組: 番号は組の数と要素の並び方。
        return !flag(word, 21) && matches!(field(word, 12, 4), 0b0000 | 0b0010 | 0b0100 | 0b0110 | 0b0111 | 0b1000 | 0b1010);
    }
    // 一つの欄か、一つの要素の全ての欄への複製。
    let (part, size) = (flag(word, 12), field(word, 10, 2));
    match field(word, 14, 2) {
        0 => true,
        1 => size % 2 == 0,
        2 => size == 0 || (size == 1 && !part),
        _ => load && !part,
    }
}

/// SIMD のレジスタ一つの読み書きとして正しい組か。
///
/// # 契約
/// - 後: Armv8.0-A の命令なら `true`
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> bool)]
const fn vector_single(word: u32) -> bool {
    // 128 ビットは、大きさの番号が 0 で opc の上位が 1 の組だけが表す。
    if flag(word, 23) && field(word, 30, 2) != 0 {
        return false;
    }
    match (flag(word, 24), flag(word, 21), field(word, 10, 2)) {
        (true, _, _) | (false, false, 0 | 1 | 3) => true,
        (false, true, 2) => flag(word, 14),
        _ => false,
    }
}

/// 番地が PC からの距離で決まる読み出し。
///
/// # 契約
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Result<Inst, Refusal>)]
const fn literal(word: u32) -> Result<Inst, Refusal> {
    let (size, widen) = match field(word, 30, 2) {
        0 => (MemSize::B4, Widen::Zero),
        1 => (MemSize::B8, Widen::Zero),
        2 => (MemSize::B4, Widen::Sign(Size::X)),
        _ => return Ok(Inst::System(System::Hint(Hint::Prefetch))),
    };
    let at = Address::Literal(signed_field(word, 5, 19).wrapping_shl(2));
    Ok(Inst::Memory(Memory::Load { size, widen, rt: reg(word, 0), at }))
}

/// 二つのレジスタが同じ番号で、その番号が 31 でないか。
///
/// # 契約
/// - 後: どちらも同じ番号の X レジスタなら `true` (31 の SP と 0 は別のレジスタ)
#[flux_rs::spec(fn(Gpr, Gpr) -> bool)]
const fn same(a: Gpr, b: Gpr) -> bool {
    match (a, b) {
        (Gpr::X(a), Gpr::X(b)) => a.get() == b.get(),
        (Gpr::X(_) | Gpr::Sp | Gpr::Zero, _) => false,
    }
}

/// 続く二つの読み書き (LDP・STP・LDNP・STNP・LDPSW)。
///
/// # 契約
/// - 拒む: 無い組か、書き込み先が重なって結果が決まらなければ `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Memory>)]
const fn pair(word: u32) -> Option<Memory> {
    let (load, mode) = (flag(word, 22), field(word, 23, 2));
    let (size, widen) = match field(word, 30, 2) {
        0 => (Size::W, Widen::Zero),
        1 if load && mode != 0 => (Size::W, Widen::Sign(Size::X)),
        2 => (Size::X, Widen::Zero),
        _ => return None,
    };
    let writeback = match mode {
        1 => Writeback::After,
        3 => Writeback::Before,
        _ => Writeback::None,
    };
    let (rt, rt2, rn) = (reg(word, 0), reg(word, 10), reg_or_sp(word, 5));
    let moved = !matches!(writeback, Writeback::None);
    if (moved && (same(rt, rn) || same(rt2, rn))) || (load && field(word, 0, 5) == field(word, 10, 5)) {
        return None;
    }
    let scale = match size {
        Size::W => 2,
        Size::X => 3,
    };
    let at = Address::Offset { rn, offset: signed_field(word, 15, 7).wrapping_shl(scale), writeback };
    Some(if load { Memory::LoadPair { size, widen, rt, rt2, at } } else { Memory::StorePair { size, rt, rt2, at } })
}

/// 一つのレジスタの読み書きと先読み、一つの単位としての演算。
///
/// # 契約
/// - 拒む: 無い組か、書き戻しと重なって結果が決まらなければ `Undefined`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Result<Inst, Refusal>)]
const fn single(word: u32) -> Result<Inst, Refusal> {
    let (rn, scale) = (reg_or_sp(word, 5), field(word, 30, 2));
    let unscaled = signed_field(word, 12, 9);
    // 先読みは、この二つ (EL0 の権限で読む形と書き戻す形) には無い。
    let mut prefetches = true;
    let at = match (flag(word, 24), flag(word, 21), field(word, 10, 2)) {
        (true, _, _) => Address::Offset { rn, offset: wide(field(word, 10, 12)).wrapping_shl(scale), writeback: Writeback::None },
        (false, false, 0) => Address::Offset { rn, offset: unscaled, writeback: Writeback::None },
        (false, false, 2) => {
            prefetches = false;
            Address::Offset { rn, offset: unscaled, writeback: Writeback::None }
        }
        (false, false, mode) => {
            prefetches = false;
            if same(reg(word, 0), rn) {
                return Err(Refusal::Undefined);
            }
            Address::Offset { rn, offset: unscaled, writeback: if mode == 1 { Writeback::After } else { Writeback::Before } }
        }
        (false, true, 2) if flag(word, 14) => Address::Index {
            rn,
            rm: reg(word, 16),
            extend: extend_kind(field(word, 13, 3)),
            amount: if flag(word, 12) { scale } else { 0 },
        },
        (false, true, 0) => {
            return match atomic(word) {
                Some(memory) => Ok(Inst::Memory(memory)),
                None => Err(Refusal::Undefined),
            };
        }
        (false, true, _) => return Err(Refusal::Undefined),
    };
    let (size, rt) = (mem_size(scale), reg(word, 0));
    match (field(word, 22, 2), size) {
        (0, _) => Ok(Inst::Memory(Memory::Store { size, rt, at })),
        (1, _) => Ok(Inst::Memory(Memory::Load { size, widen: Widen::Zero, rt, at })),
        (2, MemSize::B8) if prefetches => Ok(Inst::System(System::Hint(Hint::Prefetch))),
        (2, MemSize::B1 | MemSize::B2 | MemSize::B4) => Ok(Inst::Memory(Memory::Load { size, widen: Widen::Sign(Size::X), rt, at })),
        (3, MemSize::B1 | MemSize::B2) => Ok(Inst::Memory(Memory::Load { size, widen: Widen::Sign(Size::W), rt, at })),
        _ => Err(Refusal::Undefined),
    }
}

/// 一つの単位として読んで書き戻す演算 (LDADD・LDCLR・LDEOR・LDSET・LDSMAX・LDSMIN・LDUMAX・LDUMIN・SWP)。
///
/// # 契約
/// - 拒む: 無い組なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Memory>)]
const fn atomic(word: u32) -> Option<Memory> {
    let op = match field(word, 12, 4) {
        0 => AtomicOp::Add,
        1 => AtomicOp::Clear,
        2 => AtomicOp::Xor,
        3 => AtomicOp::Set,
        4 => AtomicOp::SignedMax,
        5 => AtomicOp::SignedMin,
        6 => AtomicOp::UnsignedMax,
        7 => AtomicOp::UnsignedMin,
        8 => AtomicOp::Swap,
        _ => return None,
    };
    let order = Order { acquire: flag(word, 23), release: flag(word, 22) };
    Some(Memory::Atomic { op, size: mem_size(field(word, 30, 2)), order, rs: reg(word, 16), rt: reg(word, 0), rn: reg_or_sp(word, 5) })
}

/// 排他の読み書き、順序つきの読み書き、比べて交換。
///
/// # 契約
/// - 拒む: 無い組か、使わない欄が埋まっているか、レジスタが重なって結果が決まらなければ `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Memory>)]
const fn exclusive(word: u32) -> Option<Memory> {
    let (load, ordered) = (flag(word, 22), flag(word, 15));
    let size = mem_size(field(word, 30, 2));
    let (rs, rt, rt2, rn) = (reg(word, 16), reg(word, 0), reg(word, 10), reg_or_sp(word, 5));
    // 使わないレジスタの欄は全て 1 でなければならない。
    let (single, statusless) = (field(word, 10, 5) == 31, field(word, 16, 5) == 31);
    match (flag(word, 23), flag(word, 21)) {
        (false, false) if !single || (load && !statusless) => None,
        (false, false) if load => Some(Memory::LoadExclusive { size, order: Order { acquire: ordered, release: false }, rt, rn }),
        (false, false) => {
            if field(word, 16, 5) == field(word, 0, 5) || same(rs, rn) {
                return None;
            }
            Some(Memory::StoreExclusive { size, order: Order { acquire: false, release: ordered }, rs, rt, rn })
        }
        (false, true) if flag(word, 31) => {
            let size = Size::from_sf(flag(word, 30));
            if load {
                if !statusless || field(word, 0, 5) == field(word, 10, 5) {
                    return None;
                }
                return Some(Memory::LoadExclusivePair { size, order: Order { acquire: ordered, release: false }, rt, rt2, rn });
            }
            let status = field(word, 16, 5);
            if status == field(word, 0, 5) || status == field(word, 10, 5) || same(rs, rn) {
                return None;
            }
            Some(Memory::StoreExclusivePair { size, order: Order { acquire: false, release: ordered }, rs, rt, rt2, rn })
        }
        (false, true) => {
            let (Some(rs), Some(rt)) = (register_pair(word, 16), register_pair(word, 0)) else { return None };
            if !single {
                return None;
            }
            let order = Order { acquire: load, release: ordered };
            Some(Memory::CompareSwapPair { size: Size::from_sf(flag(word, 30)), order, rs, rt, rn })
        }
        (true, false) if !ordered || !single || !statusless => None,
        (true, false) if load => Some(Memory::LoadAcquire { size, rt, rn }),
        (true, false) => Some(Memory::StoreRelease { size, rt, rn }),
        (true, true) => {
            if !single {
                return None;
            }
            Some(Memory::CompareSwap { size, order: Order { acquire: load, release: ordered }, rs, rt, rn })
        }
    }
}

/// ビット `low` からの番号と、その次の番号のレジスタの組 (30 の次は 31 で、0 を読む)。
///
/// # 契約
/// - 拒む: 番号が奇数なら `None`
/// - 後: 番号の順の二つのレジスタ
///
/// 篩型で絞らない: 語はビットの並びで、位置は 32 を法とする
#[flux_rs::spec(fn(u32, u32) -> Option<Pair>)]
const fn register_pair(word: u32, low: u32) -> Option<Pair> {
    if flag(word, low) {
        return None;
    }
    Some(Pair { low: reg(word, low), high: reg(word | 1u32.wrapping_shl(low), low) })
}
