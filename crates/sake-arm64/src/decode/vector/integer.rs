//! 要素ごとの整数の命令の解読。

use sake_isa::{Sign, Fraction};
use super::{Fields, float};
use crate::bits::{field, flag};
use crate::inst::{AddSub, Arrange, Inst, Lane, LaneOp, LaneUnary, LongOp, Saturate, Second, Shape, Vector, VectorLogic, ZeroTest};

/// 三つのレジスタの、同じ幅の要素の演算。
pub(super) const fn three_same(word: u32, fields: Fields) -> Option<Inst> {
    let (code, unsigned, d) = (field(word, 11, 5), fields.second, fields.is_d());
    let Fields { scalar, lane, rd, rn, rm, .. } = fields;
    if code >= 0b11000 {
        return float::three_same(word, fields);
    }
    if code == 0b00011 {
        return if scalar { None } else { Some(Inst::Vector(logic(word, fields))) };
    }
    // 飽和する演算は一つの形でも全ての幅を持ち、他の一つの形は D だけである。
    let (op, single, wide) = match (code, unsigned) {
        (0b00000, _) => (LaneOp::HalvingAdd { fraction: Fraction::Cut }, false, false),
        (0b00001, _) => (LaneOp::SaturatingAdd, true, true),
        (0b00010, _) => (LaneOp::HalvingAdd { fraction: Fraction::Rounded }, false, false),
        (0b00100, _) => (LaneOp::HalvingSub, false, false),
        (0b00101, _) => (LaneOp::SaturatingSub, true, true),
        (0b00110, _) => (LaneOp::Greater, d, true),
        (0b00111, _) => (LaneOp::GreaterEqual, d, true),
        (0b01000, _) => (LaneOp::Shift { fraction: Fraction::Cut, saturate: false }, d, true),
        (0b01001, _) => (LaneOp::Shift { fraction: Fraction::Cut, saturate: true }, true, true),
        (0b01010, _) => (LaneOp::Shift { fraction: Fraction::Rounded, saturate: false }, d, true),
        (0b01011, _) => (LaneOp::Shift { fraction: Fraction::Rounded, saturate: true }, true, true),
        (0b01100 | 0b10100, _) => (LaneOp::Max, false, false),
        (0b01101 | 0b10101, _) => (LaneOp::Min, false, false),
        (0b01110, _) => (LaneOp::Difference, false, false),
        (0b01111, _) => (LaneOp::DifferenceAdd, false, false),
        (0b10000, false) => (LaneOp::Add, d, true),
        (0b10000, true) => (LaneOp::Sub, d, true),
        (0b10001, false) => (LaneOp::Test, d, true),
        (0b10001, true) => (LaneOp::Equal, d, true),
        (0b10010, false) => (LaneOp::MulAdd, false, false),
        (0b10010, true) => (LaneOp::MulSub, false, false),
        (0b10011, false) => (LaneOp::Mul, false, false),
        (0b10011, true) if matches!(lane, Lane::B) => (LaneOp::PolyMul, false, false),
        (0b10110, _) if matches!(lane, Lane::H | Lane::S) => (LaneOp::DoubleMulHigh { fraction: Fraction::rounded_if(unsigned) }, true, false),
        (0b10111, false) => (LaneOp::Add, false, true),
        _ => return None,
    };
    if (scalar && !single) || (d && !wide) {
        return None;
    }
    let sign = Sign::from_unsigned_bit(unsigned && code != 0b10110);
    let Some(shape) = fields.shape(lane) else { return None };
    Some(Inst::Vector(if matches!(code, 0b10100 | 0b10101 | 0b10111) {
        Vector::Pairs { op, sign, shape, rd, rn, rm }
    } else {
        Vector::Lanes { op, sign, shape, rd, rn, rm: Second::All(rm) }
    }))
}

/// 三つのレジスタのビットごとの演算。
const fn logic(word: u32, fields: Fields) -> Vector {
    let op = match (fields.second, field(word, 22, 2)) {
        (false, 0) => VectorLogic::And,
        (false, 1) => VectorLogic::AndNot,
        (false, 2) => VectorLogic::Or,
        (false, _) => VectorLogic::OrNot,
        (true, 0) => VectorLogic::Xor,
        (true, 1) => VectorLogic::Select,
        (true, 2) => VectorLogic::InsertTrue,
        (true, _) => VectorLogic::InsertFalse,
    };
    let shape = Shape { lane: Lane::D, count: if fields.full { 2 } else { 1 } };
    Vector::Logic { op, shape, rd: fields.rd, rn: fields.rn, rm: fields.rm }
}

/// 三つのレジスタの、幅の違う要素の演算。
pub(super) const fn three_different(word: u32, fields: Fields) -> Option<Inst> {
    let (code, unsigned) = (field(word, 12, 4), fields.second);
    let (high, lane) = (fields.high(), fields.lane);
    let Fields { rd, rn, rm, .. } = fields;
    if fields.is_d() {
        return None;
    }
    let shape = fields.narrow(lane);
    let add_or_sub = if code & 0b0010 == 0 { AddSub::Add } else { AddSub::Sub };
    let doubles = !unsigned && matches!(lane, Lane::H | Lane::S);
    let op = match code {
        0b1001 | 0b1011 if doubles => LongOp::DoubleMulAccumulate(add_or_sub),
        0b1101 if doubles => LongOp::DoubleMul,
        _ if fields.scalar => return None,
        0b0001 | 0b0011 => {
            return Some(Inst::Vector(Vector::Wide { op: add_or_sub, sign: Sign::from_unsigned_bit(unsigned), shape, high, rd, rn, rm }));
        }
        0b0100 | 0b0110 => {
            return Some(Inst::Vector(Vector::NarrowHigh { op: add_or_sub, fraction: Fraction::rounded_if(unsigned), shape, high, rd, rn, rm }));
        }
        0b0000 | 0b0010 => LongOp::AddSub(add_or_sub),
        0b0101 => LongOp::DifferenceAdd,
        0b0111 => LongOp::Difference,
        0b1000 | 0b1010 => LongOp::MulAccumulate(add_or_sub),
        0b1100 => LongOp::Mul,
        0b1110 if !unsigned && matches!(lane, Lane::B) => LongOp::PolyMul,
        _ => return None,
    };
    Some(Inst::Vector(Vector::Long { op, sign: Sign::from_unsigned_bit(unsigned), shape, high, rd, rn, rm: Second::All(rm) }))
}

/// 一つのレジスタの要素ごとの演算。
pub(super) const fn two_misc(word: u32, fields: Fields) -> Option<Inst> {
    let (code, second, d) = (field(word, 12, 5), fields.second, fields.is_d());
    let Fields { scalar, lane, rd, rn, .. } = fields;
    if matches!(code, 0b01100..=0b01111 | 0b10110..=0b11111) {
        return float::two_misc(word, fields);
    }
    let bytes = matches!(lane, Lane::B);
    if matches!(code, 0b10010..=0b10100) {
        return narrow_misc(word, fields);
    }
    // 一つの形で使えるか、D の要素を持つか。
    let (op, single, wide) = match (code, second) {
        (0b00000 | 0b00001, _) if !scalar => return reverse(word, fields),
        (0b00010 | 0b00110, _) if !scalar && !d => {
            let Some(shape) = fields.shape(lane) else { return None };
            return Some(Inst::Vector(Vector::PairsLong { sign: Sign::from_unsigned_bit(second), accumulate: code == 0b00110, shape, rd, rn }));
        }
        (0b00011, _) => (LaneUnary::AddMixed { sign: Sign::from_unsigned_bit(second) }, true, true),
        (0b00100, false) => (LaneUnary::LeadingSigns, false, false),
        (0b00100, true) => (LaneUnary::LeadingZeros, false, false),
        (0b00101, false) if bytes => (LaneUnary::Ones, false, false),
        (0b00101, true) if bytes => (LaneUnary::Not, false, false),
        (0b00101, true) if matches!(lane, Lane::H) => (LaneUnary::ReverseBits, false, false),
        (0b00111, false) => (LaneUnary::Abs { saturate: true }, true, true),
        (0b00111, true) => (LaneUnary::Neg { saturate: true }, true, true),
        (0b01000, false) => (LaneUnary::Compare(ZeroTest::Greater), d, true),
        (0b01000, true) => (LaneUnary::Compare(ZeroTest::GreaterEqual), d, true),
        (0b01001, false) => (LaneUnary::Compare(ZeroTest::Equal), d, true),
        (0b01001, true) => (LaneUnary::Compare(ZeroTest::LessEqual), d, true),
        (0b01010, false) => (LaneUnary::Compare(ZeroTest::Less), d, true),
        (0b01011, false) => (LaneUnary::Abs { saturate: false }, d, true),
        (0b01011, true) => (LaneUnary::Neg { saturate: false }, d, true),
        _ => return None,
    };
    if (scalar && !single) || (d && !wide) {
        return None;
    }
    // RBIT は、幅の番号が 1 でも要素はバイトである。
    let lane = if matches!(op, LaneUnary::ReverseBits) { Lane::B } else { lane };
    match fields.shape(lane) {
        Some(shape) => Some(Inst::Vector(Vector::Unary { op, shape, rd, rn })),
        None => None,
    }
}

/// 塊の中の要素の並びを逆にする命令 (REV16・REV32・REV64)。
const fn reverse(word: u32, fields: Fields) -> Option<Inst> {
    let within = match (flag(word, 12), fields.second) {
        (false, false) => Lane::D,
        (false, true) => Lane::S,
        (true, false) => Lane::H,
        (true, true) => return None,
    };
    match fields.shape(fields.lane) {
        Some(shape) if fields.lane.bits() < within.bits() => {
            Some(Inst::Arrange(Arrange::Reverse { within, shape, rd: fields.rd, rn: fields.rn }))
        }
        _ => None,
    }
}

/// 狭める命令 (XTN・SQXTN・SQXTUN・UQXTN) と、幅だけずらして広げる命令 (SHLL)。
const fn narrow_misc(word: u32, fields: Fields) -> Option<Inst> {
    if fields.is_d() {
        return None;
    }
    let (shape, high) = (fields.narrow(fields.lane), fields.high());
    let Fields { scalar, rd, rn, lane, .. } = fields;
    let saturate = match (field(word, 12, 5), fields.second) {
        (0b10010, false) if !scalar => None,
        (0b10010, true) => Some(Saturate { from: Sign::Signed, to: Sign::Unsigned }),
        (0b10100, unsigned) => Some(Saturate { from: Sign::from_unsigned_bit(unsigned), to: Sign::from_unsigned_bit(unsigned) }),
        (0b10011, true) if !scalar => {
            return Some(Inst::Vector(Vector::Widen { sign: Sign::Unsigned, amount: lane.bits(), shape, high, rd, rn }));
        }
        _ => return None,
    };
    Some(Inst::Vector(Vector::Narrow { saturate, fraction: Fraction::Cut, amount: 0, shape, high, rd, rn }))
}

/// 全ての要素を一つにまとめる命令と、二つの要素を一つにする形。
pub(super) const fn across(word: u32, fields: Fields) -> Option<Inst> {
    let (code, sign) = (field(word, 12, 5), Sign::from_unsigned_bit(fields.second));
    let Fields { scalar, full, lane, rd, rn, .. } = fields;
    if matches!(code, 0b01100 | 0b01101 | 0b01111) {
        return float::across(word, fields);
    }
    if scalar {
        let shape = Shape { lane: Lane::D, count: 2 };
        return if code == 0b11011 && sign.is_signed() && fields.is_d() {
            Some(Inst::Vector(Vector::Across { op: LaneOp::Add, sign, shape, rd, rn }))
        } else {
            None
        };
    }
    if !(matches!(lane, Lane::B | Lane::H) || (full && matches!(lane, Lane::S))) {
        return None;
    }
    let Some(shape) = fields.shape(lane) else { return None };
    let op = match code {
        0b00011 => return Some(Inst::Vector(Vector::AcrossLong { sign, shape, rd, rn })),
        0b01010 => LaneOp::Max,
        0b11010 => LaneOp::Min,
        0b11011 if sign.is_signed() => LaneOp::Add,
        _ => return None,
    };
    Some(Inst::Vector(Vector::Across { op, sign, shape, rd, rn }))
}
