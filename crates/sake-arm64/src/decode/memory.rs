//! メモリに触れる命令の解読。

use super::register::extend_kind;
use super::{mem_size, reg, reg_or_sp, vector_memory};
use crate::bits::{field, flag, signed_field, wide};
use crate::inst::{Address, AtomicOp, Hint, Inst, MemSize, Memory, Order, Pair, System, Widen, Writeback};
use crate::state::{Gpr, Size};

/// メモリに触れる命令。
///
/// # 契約
/// - 拒む: この CPU に無いか、結果が一つに決まらない組なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Inst>)]
pub(super) const fn decode(word: u32) -> Option<Inst> {
    if flag(word, 26) {
        return vector_memory::decode(word);
    }
    let memory = match (field(word, 27, 3), field(word, 23, 2)) {
        (0b001, 0 | 1) => exclusive(word),
        (0b011, 0 | 1) => return Some(literal(word)),
        (0b101, _) => pair(word),
        (0b111, _) => return single(word),
        _ => None,
    };
    match memory {
        Some(memory) => Some(Inst::Memory(memory)),
        None => None,
    }
}

/// 番地が PC からの距離で決まる読み出し。
///
/// # 契約
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Inst)]
const fn literal(word: u32) -> Inst {
    let (size, widen) = match field(word, 30, 2) {
        0 => (MemSize::B4, Widen::Zero),
        1 => (MemSize::B8, Widen::Zero),
        2 => (MemSize::B4, Widen::Sign(Size::X)),
        _ => return Inst::System(System::Hint(Hint::Prefetch)),
    };
    let at = Address::Literal(signed_field(word, 5, 19).wrapping_shl(2));
    Inst::Memory(Memory::Load { size, widen, rt: reg(word, 0), at })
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
    let (rt, rt2, rn) = (reg(word, 0), reg(word, 10), reg_or_sp(word, 5));
    let moved = mode % 2 == 1;
    if (moved && (same(rt, rn) || same(rt2, rn))) || (load && field(word, 0, 5) == field(word, 10, 5)) {
        return None;
    }
    let scale = match size {
        Size::W => 2,
        Size::X => 3,
    };
    let at = moved_pair(word, scale);
    Some(if load { Memory::LoadPair { size, widen, rt, rt2, at } } else { Memory::StorePair { size, rt, rt2, at } })
}

/// 続く二つの読み書きの番地。即値は 2^`scale` 倍する。
///
/// # 契約
/// - 後: 語が表す番地と書き戻し
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, u32) -> Address)]
pub(super) const fn moved_pair(word: u32, scale: u32) -> Address {
    let writeback = match field(word, 23, 2) {
        1 => Writeback::After,
        3 => Writeback::Before,
        _ => Writeback::None,
    };
    Address::Offset { rn: reg_or_sp(word, 5), offset: signed_field(word, 15, 7).wrapping_shl(scale), writeback }
}

/// 一つのレジスタの読み書きの番地。ずらす量は `scale`。
///
/// # 契約
/// - 拒む: 番地の形でなければ `None`
/// - 後: 語が表す番地
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, u32) -> Option<Address>)]
pub(super) const fn indexed(word: u32, scale: u32) -> Option<Address> {
    let rn = reg_or_sp(word, 5);
    let unscaled = signed_field(word, 12, 9);
    Some(match (flag(word, 24), flag(word, 21), field(word, 10, 2)) {
        (true, _, _) => Address::Offset { rn, offset: wide(field(word, 10, 12)).wrapping_shl(scale), writeback: Writeback::None },
        (false, false, 0 | 2) => Address::Offset { rn, offset: unscaled, writeback: Writeback::None },
        (false, false, 1) => Address::Offset { rn, offset: unscaled, writeback: Writeback::After },
        (false, false, _) => Address::Offset { rn, offset: unscaled, writeback: Writeback::Before },
        (false, true, 2) if flag(word, 14) => Address::Index {
            rn,
            rm: reg(word, 16),
            extend: extend_kind(field(word, 13, 3)),
            amount: if flag(word, 12) { scale } else { 0 },
        },
        (false, true, _) => return None,
    })
}

/// 一つのレジスタの読み書きと先読み、一つの単位としての演算。
///
/// # 契約
/// - 拒む: 無い組か、書き戻しと重なって結果が決まらなければ `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Inst>)]
const fn single(word: u32) -> Option<Inst> {
    let scale = field(word, 30, 2);
    let plain = !flag(word, 24) && !flag(word, 21);
    if !flag(word, 24) && flag(word, 21) && field(word, 10, 2) == 0 {
        return match atomic(word) {
            Some(memory) => Some(Inst::Memory(memory)),
            None => None,
        };
    }
    // 書き戻す基底と、読み書きするレジスタが重なる組。
    if plain && flag(word, 10) && same(reg(word, 0), reg_or_sp(word, 5)) {
        return None;
    }
    let Some(at) = indexed(word, scale) else { return None };
    // 先読みは、EL0 の権限で読む形と書き戻す形には無い。
    let prefetches = !plain || field(word, 10, 2) == 0;
    let (size, rt) = (mem_size(scale), reg(word, 0));
    match (field(word, 22, 2), size) {
        (0, _) => Some(Inst::Memory(Memory::Store { size, rt, at })),
        (1, _) => Some(Inst::Memory(Memory::Load { size, widen: Widen::Zero, rt, at })),
        (2, MemSize::B8) if prefetches => Some(Inst::System(System::Hint(Hint::Prefetch))),
        (2, MemSize::B1 | MemSize::B2 | MemSize::B4) => Some(Inst::Memory(Memory::Load { size, widen: Widen::Sign(Size::X), rt, at })),
        (3, MemSize::B1 | MemSize::B2) => Some(Inst::Memory(Memory::Load { size, widen: Widen::Sign(Size::W), rt, at })),
        _ => None,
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
