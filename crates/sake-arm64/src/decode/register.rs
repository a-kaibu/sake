//! レジスタどうしのデータ処理の解読。

use super::immediate::{logic_kind, set_flags};
use super::{Refusal, cond, mem_size, reg, reg_or_sp, shift_kind, size};
use crate::bits::{field, flag, wide};
use crate::inst::{AddSub, CompareWith, CrcPoly, Data, Extend, Inst, Operand, Otherwise, SetFlags, Unary};
use crate::state::{Nzcv, Size};

/// レジスタどうしのデータ処理の命令。
///
/// # 契約
/// - 拒む: この CPU に無い組なら `Undefined`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Result<Inst, Refusal>)]
pub(super) const fn decode(word: u32) -> Result<Inst, Refusal> {
    let data = match (flag(word, 28), field(word, 21, 4)) {
        (false, 0b0000..=0b0111) => logic(word),
        (false, 0b1000 | 0b1010 | 0b1100 | 0b1110) => add_sub_shifted(word),
        (false, 0b1001) => add_sub_extended(word),
        (true, 0b0000) => add_sub_carry(word),
        (true, 0b0010) => compare(word),
        (true, 0b0100) => select(word),
        (true, 0b0110) if flag(word, 30) => unary(word),
        (true, 0b0110) => binary(word),
        (true, 0b1000..=0b1111) => multiply(word),
        _ => None,
    };
    match data {
        Some(data) => Ok(Inst::Data(data)),
        None => Err(Refusal::Undefined),
    }
}

/// 足すか引くか (ビット 30)。
///
/// # 契約
/// - 後: ビット 30 が 1 なら引く
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> AddSub)]
pub(super) const fn add_or_sub(word: u32) -> AddSub {
    if flag(word, 30) { AddSub::Sub } else { AddSub::Add }
}

/// ずらしたレジスタのオペランド。
///
/// # 契約
/// - 拒む: ずらす量が幅を越えれば `None`
/// - 後: ビット 16 からのレジスタを、ビット 22 からの種類とビット 10 からの量でずらすオペランド
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Operand>)]
const fn shifted(word: u32) -> Option<Operand> {
    let amount = field(word, 10, 6);
    if amount >= size(word).bits() {
        return None;
    }
    Some(Operand::Shifted { reg: reg(word, 16), shift: shift_kind(field(word, 22, 2)), amount })
}

/// ビットごとの演算。
///
/// # 契約
/// - 拒む: ずらす量が幅を越えれば `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Data>)]
const fn logic(word: u32) -> Option<Data> {
    let Some(rhs) = shifted(word) else { return None };
    let (op, flags) = logic_kind(word);
    Some(Data::Logic { op, size: size(word), flags, invert: flag(word, 21), rd: reg(word, 0), rn: reg(word, 5), rhs })
}

/// ずらしたレジスタの足し算・引き算。
///
/// # 契約
/// - 拒む: ずらす量が幅を越えるか、種類が右回しなら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Data>)]
const fn add_sub_shifted(word: u32) -> Option<Data> {
    if field(word, 22, 2) == 3 {
        return None;
    }
    let Some(rhs) = shifted(word) else { return None };
    let flags = set_flags(flag(word, 29));
    Some(Data::AddSub { op: add_or_sub(word), size: size(word), flags, rd: reg(word, 0), rn: reg(word, 5), rhs })
}

/// 広げたレジスタの足し算・引き算。
///
/// # 契約
/// - 拒む: ずらす量が 4 を越えれば `None`
/// - 後: 語が表す命令 (一つ目と、フラグを書かない形の書き込み先の 31 番は SP)
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Data>)]
const fn add_sub_extended(word: u32) -> Option<Data> {
    let amount = field(word, 10, 3);
    if amount > 4 {
        return None;
    }
    let flags = set_flags(flag(word, 29));
    let rd = match flags {
        SetFlags::Keep => reg_or_sp(word, 0),
        SetFlags::Write => reg(word, 0),
    };
    let rhs = Operand::Extended { reg: reg(word, 16), extend: extend_kind(field(word, 13, 3)), amount };
    Some(Data::AddSub { op: add_or_sub(word), size: size(word), flags, rd, rn: reg_or_sp(word, 5), rhs })
}

/// 広げ方の番号 (下位 3 ビット) が表す広げ方。
///
/// # 契約
/// - 後: 0 から順に UXTB・UXTH・UXTW・UXTX・SXTB・SXTH・SXTW・SXTX
///
/// 篩型で絞らない: 欄の値で、下位 3 ビットだけを読む
#[flux_rs::spec(fn(u32) -> Extend)]
pub(super) const fn extend_kind(bits: u32) -> Extend {
    match bits % 8 {
        0 => Extend::Uxtb,
        1 => Extend::Uxth,
        2 => Extend::Uxtw,
        3 => Extend::Uxtx,
        4 => Extend::Sxtb,
        5 => Extend::Sxth,
        6 => Extend::Sxtw,
        _ => Extend::Sxtx,
    }
}

/// 桁上がりつきの足し算・引き算。
///
/// # 契約
/// - 拒む: ビット 10 から 15 が 0 でなければ `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Data>)]
const fn add_sub_carry(word: u32) -> Option<Data> {
    if field(word, 10, 6) != 0 {
        return None;
    }
    let flags = set_flags(flag(word, 29));
    Some(Data::AddSubCarry { op: add_or_sub(word), size: size(word), flags, rd: reg(word, 0), rn: reg(word, 5), rm: reg(word, 16) })
}

/// 条件つき比較。
///
/// # 契約
/// - 拒む: ビット 29 が 0 か、ビット 10 か 4 が 1 なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Data>)]
const fn compare(word: u32) -> Option<Data> {
    if !flag(word, 29) || flag(word, 10) || flag(word, 4) {
        return None;
    }
    let rhs = if flag(word, 11) { CompareWith::Imm(wide(field(word, 16, 5))) } else { CompareWith::Reg(reg(word, 16)) };
    let otherwise = Nzcv::from_bits(field(word, 0, 4));
    Some(Data::Compare { op: add_or_sub(word), size: size(word), cond: cond(field(word, 12, 4)), rn: reg(word, 5), rhs, otherwise })
}

/// 条件つき選択。
///
/// # 契約
/// - 拒む: ビット 29 か 11 が 1 なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Data>)]
const fn select(word: u32) -> Option<Data> {
    if flag(word, 29) || flag(word, 11) {
        return None;
    }
    let otherwise = match (flag(word, 30), flag(word, 10)) {
        (false, false) => Otherwise::Same,
        (false, true) => Otherwise::Increment,
        (true, false) => Otherwise::Invert,
        (true, true) => Otherwise::Negate,
    };
    Some(Data::Select { otherwise, size: size(word), cond: cond(field(word, 12, 4)), rd: reg(word, 0), rn: reg(word, 5), rm: reg(word, 16) })
}

/// 二つのレジスタの割り算・シフト・CRC。
///
/// # 契約
/// - 拒む: ビット 29 が 1、無い番号、CRC の幅が sf と合わなければ `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Data>)]
const fn binary(word: u32) -> Option<Data> {
    if flag(word, 29) {
        return None;
    }
    let (size, rd, rn, rm) = (size(word), reg(word, 0), reg(word, 5), reg(word, 16));
    match field(word, 10, 6) {
        0b00_0010 => Some(Data::Divide { signed: false, size, rd, rn, rm }),
        0b00_0011 => Some(Data::Divide { signed: true, size, rd, rn, rm }),
        0b00_1000..=0b00_1011 => Some(Data::ShiftBy { shift: shift_kind(field(word, 10, 2)), size, rd, rn, rm }),
        0b01_0000..=0b01_0111 if (field(word, 10, 2) == 3) == flag(word, 31) => Some(Data::Crc {
            poly: if flag(word, 12) { CrcPoly::Castagnoli } else { CrcPoly::Ieee },
            width: mem_size(field(word, 10, 2)),
            rd,
            rn,
            rm,
        }),
        _ => None,
    }
}

/// 一つのレジスタの並べ替えと数え上げ。
///
/// # 契約
/// - 拒む: ビット 29 が 1 か、無い番号なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Data>)]
const fn unary(word: u32) -> Option<Data> {
    if flag(word, 29) {
        return None;
    }
    let size = size(word);
    let op = match (field(word, 10, 11), size) {
        (0, _) => Unary::ReverseBits,
        (1, _) => Unary::ReverseBytesIn16,
        (2, Size::W) | (3, Size::X) => Unary::ReverseBytes,
        (2, Size::X) => Unary::ReverseBytesIn32,
        (4, _) => Unary::LeadingZeros,
        (5, _) => Unary::LeadingSigns,
        _ => return None,
    };
    Some(Data::Unary { op, size, rd: reg(word, 0), rn: reg(word, 5) })
}

/// 掛け算。
///
/// # 契約
/// - 拒む: ビット 29 か 30 が 1、または無い番号なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Data>)]
const fn multiply(word: u32) -> Option<Data> {
    if field(word, 29, 2) != 0 {
        return None;
    }
    let (rd, rn, rm, ra) = (reg(word, 0), reg(word, 5), reg(word, 16), reg(word, 10));
    let op = if flag(word, 15) { AddSub::Sub } else { AddSub::Add };
    let signed = !flag(word, 23);
    match (field(word, 21, 2), flag(word, 23), size(word), op) {
        (0, false, size, _) => Some(Data::MultiplyAdd { op, size, rd, rn, rm, ra }),
        (1, _, Size::X, _) => Some(Data::MultiplyAddLong { op, signed, rd, rn, rm, ra }),
        (2, _, Size::X, AddSub::Add) if field(word, 10, 5) == 31 => Some(Data::MultiplyHigh { signed, rd, rn, rm }),
        _ => None,
    }
}
