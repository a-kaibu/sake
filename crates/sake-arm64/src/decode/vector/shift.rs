//! 即値だけずらす命令と、固定小数点の変換の解読。

use sake_isa::{Sign, Fraction};
use super::Fields;
use crate::bits::field;
use crate::fp::{Fixed, Precision, Rounding};
use crate::inst::{Float, FloatUnary, Inst, Lane, Saturate, ShiftOp, Vector};
use crate::state::Size;

/// 即値だけずらす命令。
pub(super) const fn decode(word: u32, fields: Fields) -> Option<Inst> {
    let Fields { scalar, second, rd, rn, .. } = fields;
    let place = field(word, 16, 7);
    // 幅は、番号の一番上の 1 のビットの位置で表す。
    let lane = match place {
        0..=7 => return None,
        8..=15 => Lane::B,
        16..=31 => Lane::H,
        32..=63 => Lane::S,
        _ => Lane::D,
    };
    let (left, right) = (place.wrapping_sub(lane.bits()), lane.bits().wrapping_mul(2).wrapping_sub(place));
    let code = field(word, 11, 5);
    let wide = matches!(lane, Lane::D);
    if code >= 0b10000 && code <= 0b10100 {
        return if wide { None } else { resize(code, fields, lane, (left, right)) };
    }
    let Some(shape) = fields.shape(lane) else { return None };
    if matches!(code, 0b11100 | 0b11111) {
        let (precision, size) = match lane {
            Lane::S => (Precision::Single, Size::W),
            Lane::D => (Precision::Double, Size::X),
            Lane::B | Lane::H => return None,
        };
        let form = Fixed { size, sign: Sign::from_unsigned_bit(second), fraction: right };
        let op = if code == 0b11100 { FloatUnary::FromFixed(form) } else { FloatUnary::ToFixed(form, Rounding::Zero) };
        return Some(Inst::Float(Float::Unary { op, precision, count: shape.count, rd, rn }));
    }
    let (op, amount, single) = match (code, second) {
        (0b00000 | 0b00010 | 0b00100 | 0b00110, _) => {
            (ShiftOp::Right { sign: Sign::from_unsigned_bit(second), fraction: Fraction::rounded_if(code & 0b00100 != 0), accumulate: code & 0b00010 != 0 }, right, wide)
        }
        (0b01000, true) => (ShiftOp::RightInsert, right, wide),
        (0b01010, false) => (ShiftOp::Left, left, wide),
        (0b01010, true) => (ShiftOp::LeftInsert, left, wide),
        (0b01100, true) => (ShiftOp::LeftSaturate(Saturate { from: Sign::Signed, to: Sign::Unsigned }), left, true),
        (0b01110, _) => (ShiftOp::LeftSaturate(Saturate { from: Sign::from_unsigned_bit(second), to: Sign::from_unsigned_bit(second) }), left, true),
        _ => return None,
    };
    if scalar && !single {
        return None;
    }
    Some(Inst::Vector(Vector::Shift { op, amount, shape, rd, rn }))
}

/// ずらして狭めるか、広げてずらす命令。`amounts` は左と右の量。
const fn resize(code: u32, fields: Fields, lane: Lane, amounts: (u32, u32)) -> Option<Inst> {
    let Fields { scalar, second, rd, rn, .. } = fields;
    let (shape, high) = (fields.narrow(lane), fields.high());
    let saturate = match (code, second) {
        (0b10000 | 0b10001, false) if !scalar => None,
        (0b10000 | 0b10001, true) => Some(Saturate { from: Sign::Signed, to: Sign::Unsigned }),
        (0b10010 | 0b10011, _) => Some(Saturate { from: Sign::from_unsigned_bit(second), to: Sign::from_unsigned_bit(second) }),
        (0b10100, _) if !scalar => {
            return Some(Inst::Vector(Vector::Widen { sign: Sign::from_unsigned_bit(second), amount: amounts.0, shape, high, rd, rn }));
        }
        _ => return None,
    };
    Some(Inst::Vector(Vector::Narrow { saturate, fraction: Fraction::rounded_if(code & 1 == 1), amount: amounts.1, shape, high, rd, rn }))
}
