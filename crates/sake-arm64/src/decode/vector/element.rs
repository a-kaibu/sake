//! 二つ目のオペランドがレジスタの一つの要素である命令の解読。

use super::Fields;
use crate::bits::{field, flag};
use crate::fp::Precision;
use crate::inst::{AddSub, Float, FloatOp, Inst, Lane, LaneOp, LongOp, Second, Vector};
use crate::state::Vreg;

/// 二つ目が一つの要素である命令。
///
/// # 契約
/// - 拒む: この CPU に無い命令なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Fields) -> Option<Inst>)]
pub(super) const fn decode(word: u32, fields: Fields) -> Option<Inst> {
    let Fields { scalar, second, lane, rd, rn, .. } = fields;
    let (low, middle, high_bit) = (field(word, 20, 1), field(word, 21, 1), field(word, 11, 1));
    let index = match lane {
        Lane::H => high_bit.wrapping_mul(4).wrapping_add(middle.wrapping_mul(2)).wrapping_add(low),
        Lane::S => high_bit.wrapping_mul(2).wrapping_add(middle),
        Lane::D if middle == 0 => high_bit,
        Lane::B | Lane::D => return None,
    };
    // H の番号は 3 ビットなので、レジスタは V0 から V15 だけを指す。
    let rm = Second::One(if matches!(lane, Lane::H) { Vreg::new(field(word, 16, 4).to_le_bytes()[0]) } else { fields.rm }, index);
    let code = field(word, 12, 4);
    let float = match (code, second) {
        (0b0001, false) => Some(FloatOp::MulAdd),
        (0b0101, false) => Some(FloatOp::MulSub),
        (0b1001, false) => Some(FloatOp::Mul),
        (0b1001, true) => Some(FloatOp::MulExtended),
        _ => None,
    };
    if let Some(op) = float {
        let precision = match lane {
            Lane::S => Precision::Single,
            Lane::D => Precision::Double,
            Lane::B | Lane::H => return None,
        };
        return match fields.shape(lane) {
            Some(shape) => Some(Inst::Float(Float::Lanes { op, precision, count: shape.count, rd, rn, rm })),
            None => None,
        };
    }
    if fields.is_d() {
        return None;
    }
    let add_or_sub = if flag(word, 14) { AddSub::Sub } else { AddSub::Add };
    // 二倍の積の命令だけが、一つの形を持つ。
    let same = match (code, second) {
        (0b1100, false) => Some(LaneOp::DoubleMulHigh { round: false }),
        (0b1101, false) => Some(LaneOp::DoubleMulHigh { round: true }),
        (0b0000, true) if !scalar => Some(LaneOp::MulAdd),
        (0b0100, true) if !scalar => Some(LaneOp::MulSub),
        (0b1000, false) if !scalar => Some(LaneOp::Mul),
        _ => None,
    };
    if let Some(op) = same {
        return match fields.shape(lane) {
            Some(shape) => Some(Inst::Vector(Vector::Lanes { op, signed: true, shape, rd, rn, rm })),
            None => None,
        };
    }
    let op = match (code, second) {
        (0b0011 | 0b0111, false) => LongOp::DoubleMulAccumulate(add_or_sub),
        (0b1011, false) => LongOp::DoubleMul,
        (0b0010 | 0b0110, _) if !scalar => LongOp::MulAccumulate(add_or_sub),
        (0b1010, _) if !scalar => LongOp::Mul,
        _ => return None,
    };
    Some(Inst::Vector(Vector::Long { op, signed: !second, shape: fields.narrow(lane), high: fields.high(), rd, rn, rm }))
}
