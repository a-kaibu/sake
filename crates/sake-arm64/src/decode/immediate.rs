//! 即値を使うデータ処理の解読。

use super::{reg, reg_or_sp, size};
use crate::alu::logical_immediate;
use crate::bits::{field, flag, sign_extend, wide};
use crate::inst::{Data, FieldFill, Inst, Logic, MoveWide, Operand, SetFlags};
use crate::state::Size;

/// 即値を使うデータ処理の命令。
#[flux_rs::spec(fn(u32) -> Option<Inst>)]
pub(super) const fn decode(word: u32) -> Option<Inst> {
    let data = match field(word, 23, 3) {
        0b000 | 0b001 => Some(address(word)),
        0b010 => Some(add_sub(word)),
        0b100 => logic(word),
        0b101 => move_wide(word),
        0b110 => bitfield(word),
        0b111 => extract(word),
        _ => None,
    };
    match data {
        Some(data) => Some(Inst::Data(data)),
        None => None,
    }
}

/// ADR と ADRP。
#[flux_rs::spec(fn(u32) -> Data)]
const fn address(word: u32) -> Data {
    let page = flag(word, 31);
    let offset = sign_extend(wide(field(word, 5, 19).wrapping_shl(2) | field(word, 29, 2)), 21);
    Data::Address { rd: reg(word, 0), page, offset: if page { offset.wrapping_shl(12) } else { offset } }
}

/// 即値の足し算・引き算。
#[flux_rs::spec(fn(u32) -> Data)]
const fn add_sub(word: u32) -> Data {
    let imm = wide(field(word, 10, 12));
    let flags = set_flags(flag(word, 29));
    Data::AddSub {
        op: super::register::add_or_sub(word),
        size: size(word),
        flags,
        rd: match flags {
            SetFlags::Keep => reg_or_sp(word, 0),
            SetFlags::Write => reg(word, 0),
        },
        rn: reg_or_sp(word, 5),
        rhs: Operand::Imm(if flag(word, 22) { imm.wrapping_shl(12) } else { imm }),
    }
}

/// フラグを書くかどうかのビットの意味。
#[flux_rs::spec(fn(bool) -> SetFlags)]
pub(super) const fn set_flags(write: bool) -> SetFlags {
    if write { SetFlags::Write } else { SetFlags::Keep }
}

/// 即値のビットごとの演算。
#[flux_rs::spec(fn(u32) -> Option<Data>)]
const fn logic(word: u32) -> Option<Data> {
    let size = size(word);
    let Some(imm) = logical_immediate(size, flag(word, 22), field(word, 16, 6), field(word, 10, 6)) else {
        return None;
    };
    let (op, flags) = logic_kind(word);
    let rd = match flags {
        SetFlags::Keep => reg_or_sp(word, 0),
        SetFlags::Write => reg(word, 0),
    };
    Some(Data::Logic { op, size, flags, invert: false, rd, rn: reg(word, 5), rhs: Operand::Imm(imm) })
}

/// ビットごとの演算の種類 (ビット 29 と 30)。
#[flux_rs::spec(fn(u32) -> (Logic, SetFlags))]
pub(super) const fn logic_kind(word: u32) -> (Logic, SetFlags) {
    match field(word, 29, 2) {
        0 => (Logic::And, SetFlags::Keep),
        1 => (Logic::Orr, SetFlags::Keep),
        2 => (Logic::Eor, SetFlags::Keep),
        _ => (Logic::And, SetFlags::Write),
    }
}

/// 16 ビットの即値を置く命令。
#[flux_rs::spec(fn(u32) -> Option<Data>)]
const fn move_wide(word: u32) -> Option<Data> {
    let op = match field(word, 29, 2) {
        0 => MoveWide::Not,
        2 => MoveWide::Zero,
        3 => MoveWide::Keep,
        _ => return None,
    };
    let (size, shift) = (size(word), field(word, 21, 2).wrapping_mul(16));
    if shift >= size.bits() {
        return None;
    }
    Some(Data::MoveWide { op, size, rd: reg(word, 0), imm: wide(field(word, 5, 16)), shift })
}

/// ビット欄の移動。
#[flux_rs::spec(fn(u32) -> Option<Data>)]
const fn bitfield(word: u32) -> Option<Data> {
    let fill = match field(word, 29, 2) {
        0 => FieldFill::Sign,
        1 => FieldFill::Keep,
        2 => FieldFill::Zero,
        _ => return None,
    };
    let (size, immr, imms) = (size(word), field(word, 16, 6), field(word, 10, 6));
    if flag(word, 22) != flag(word, 31) || immr >= size.bits() || imms >= size.bits() {
        return None;
    }
    Some(Data::Bitfield { fill, size, rd: reg(word, 0), rn: reg(word, 5), immr, imms })
}

/// EXTR。
#[flux_rs::spec(fn(u32) -> Option<Data>)]
const fn extract(word: u32) -> Option<Data> {
    let (size, lsb): (Size, u32) = (size(word), field(word, 10, 6));
    if field(word, 29, 2) != 0 || flag(word, 21) || flag(word, 22) != flag(word, 31) || lsb >= size.bits() {
        return None;
    }
    Some(Data::Extract { size, rd: reg(word, 0), rn: reg(word, 5), rm: reg(word, 16), lsb })
}
