//! 並んだ要素の浮動小数点の命令の解読。形式はビット 22、ビット 23 は演算の番号の続きである。

use super::Fields;
use crate::bits::{field, flag};
use crate::fp::{Extreme, Fixed, Precision, Rounding};
use crate::inst::{Float, FloatOp, FloatUnary, Inst, Lane, LaneUnary, Second, Vector, ZeroTest};
use crate::state::Size;

/// 形式と、要素の数。
///
/// # 契約
/// - 拒む: 64 ビットの半分のレジスタに倍精度を並べる形なら `None`
/// - 後: ビット 22 の形式と、レジスタの使う所を埋める数
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Fields) -> Option<(Precision, u32)>)]
const fn format(word: u32, fields: Fields) -> Option<(Precision, u32)> {
    let (precision, lane) = if flag(word, 22) { (Precision::Double, Lane::D) } else { (Precision::Single, Lane::S) };
    match fields.shape(lane) {
        Some(shape) => Some((precision, shape.count)),
        None => None,
    }
}

/// 三つのレジスタの、同じ幅の要素の演算。
///
/// # 契約
/// - 拒む: 無い組なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Fields) -> Option<Inst>)]
pub(super) const fn three_same(word: u32, fields: Fields) -> Option<Inst> {
    let Some((precision, count)) = format(word, fields) else { return None };
    let Fields { scalar, second, rd, rn, rm, .. } = fields;
    let (code, upper) = (field(word, 11, 3), flag(word, 23));
    let extreme = FloatOp::Extreme(Extreme { largest: !upper, number: code == 0b000 });
    // 演算、一つの形を持つか、隣どうしの演算か。
    let (op, single, pairs) = match (second, upper, code) {
        (false, _, 0b000 | 0b110) => (extreme, false, false),
        (true, _, 0b000 | 0b110) => (extreme, false, true),
        (false, false, 0b001) => (FloatOp::MulAdd, false, false),
        (false, true, 0b001) => (FloatOp::MulSub, false, false),
        (false, false, 0b010) => (FloatOp::Add, false, false),
        (false, true, 0b010) => (FloatOp::Sub, false, false),
        (true, false, 0b010) => (FloatOp::Add, false, true),
        (true, true, 0b010) => (FloatOp::Difference, true, false),
        (false, false, 0b011) => (FloatOp::MulExtended, true, false),
        (true, false, 0b011) => (FloatOp::Mul, false, false),
        (false, false, 0b100) => (FloatOp::Equal, true, false),
        (true, false, 0b100) => (FloatOp::GreaterEqual, true, false),
        (true, true, 0b100) => (FloatOp::Greater, true, false),
        (true, false, 0b101) => (FloatOp::AbsGreaterEqual, true, false),
        (true, true, 0b101) => (FloatOp::AbsGreater, true, false),
        (false, false, 0b111) => (FloatOp::ReciprocalStep, true, false),
        (false, true, 0b111) => (FloatOp::RootStep, true, false),
        (true, false, 0b111) => (FloatOp::Div, false, false),
        _ => return None,
    };
    if scalar && !single {
        return None;
    }
    Some(Inst::Float(if pairs {
        Float::Pairs { op, precision, count, rd, rn, rm }
    } else {
        Float::Lanes { op, precision, count, rd, rn, rm: Second::All(rm) }
    }))
}

/// 全ての要素を一つにまとめる命令と、二つの要素を一つにする形。
///
/// # 契約
/// - 拒む: 無い組なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Fields) -> Option<Inst>)]
pub(super) const fn across(word: u32, fields: Fields) -> Option<Inst> {
    let Fields { scalar, full, second, rd, rn, .. } = fields;
    let (code, upper, double) = (field(word, 12, 5), flag(word, 23), flag(word, 22));
    // 並んだ形は、単精度の四つだけである。
    if !second || (!scalar && (double || !full)) {
        return None;
    }
    let op = match code {
        0b01100 | 0b01111 => FloatOp::Extreme(Extreme { largest: !upper, number: code == 0b01100 }),
        0b01101 if scalar && !upper => FloatOp::Add,
        _ => return None,
    };
    let precision = if double { Precision::Double } else { Precision::Single };
    Some(Inst::Float(Float::Across { op, precision, count: if scalar { 2 } else { 4 }, rd, rn }))
}

/// 一つのレジスタの要素ごとの演算。
///
/// # 契約
/// - 拒む: 無い組なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Fields) -> Option<Inst>)]
pub(super) const fn two_misc(word: u32, fields: Fields) -> Option<Inst> {
    let Fields { scalar, second, rd, rn, .. } = fields;
    let (code, upper, double) = (field(word, 12, 5), flag(word, 23), flag(word, 22));
    if !upper && matches!(code, 0b10110 | 0b10111) {
        return resize(word, fields);
    }
    let Some((precision, count)) = format(word, fields) else { return None };
    let form = Fixed { size: if double { Size::X } else { Size::W }, signed: !second, fraction: 0 };
    let (op, single) = match (code, upper, second) {
        (0b01100, true, false) => (FloatUnary::Compare(ZeroTest::Greater), true),
        (0b01100, true, true) => (FloatUnary::Compare(ZeroTest::GreaterEqual), true),
        (0b01101, true, false) => (FloatUnary::Compare(ZeroTest::Equal), true),
        (0b01101, true, true) => (FloatUnary::Compare(ZeroTest::LessEqual), true),
        (0b01110, true, false) => (FloatUnary::Compare(ZeroTest::Less), true),
        (0b01111, true, false) => (FloatUnary::Abs, false),
        (0b01111, true, true) => (FloatUnary::Neg, false),
        (0b11000, false, false) => (FloatUnary::Round { rounding: Some(Rounding::Nearest), exact: false }, false),
        (0b11000, false, true) => (FloatUnary::Round { rounding: Some(Rounding::Away), exact: false }, false),
        (0b11000, true, false) => (FloatUnary::Round { rounding: Some(Rounding::Up), exact: false }, false),
        (0b11001, false, false) => (FloatUnary::Round { rounding: Some(Rounding::Down), exact: false }, false),
        (0b11001, false, true) => (FloatUnary::Round { rounding: None, exact: true }, false),
        (0b11001, true, false) => (FloatUnary::Round { rounding: Some(Rounding::Zero), exact: false }, false),
        (0b11001, true, true) => (FloatUnary::Round { rounding: None, exact: false }, false),
        (0b11010, false, _) => (FloatUnary::ToFixed(form, Rounding::Nearest), true),
        (0b11010, true, _) => (FloatUnary::ToFixed(form, Rounding::Up), true),
        (0b11011, false, _) => (FloatUnary::ToFixed(form, Rounding::Down), true),
        (0b11011, true, _) => (FloatUnary::ToFixed(form, Rounding::Zero), true),
        (0b11100, false, _) => (FloatUnary::ToFixed(form, Rounding::Away), true),
        (0b11101, false, _) => (FloatUnary::FromFixed(form), true),
        (0b11100, true, _) if !scalar && !double => {
            let op = if second { LaneUnary::ReciprocalRoot } else { LaneUnary::Reciprocal };
            return match fields.shape(Lane::S) {
                Some(shape) => Some(Inst::Vector(Vector::Unary { op, shape, rd, rn })),
                None => None,
            };
        }
        (0b11101, true, false) => (FloatUnary::Reciprocal, true),
        (0b11101, true, true) => (FloatUnary::ReciprocalRoot, true),
        (0b11111, true, false) if scalar => (FloatUnary::ReciprocalExponent, true),
        (0b11111, true, true) => (FloatUnary::Root, false),
        _ => return None,
    };
    if scalar && !single {
        return None;
    }
    Some(Inst::Float(Float::Unary { op, precision, count, rd, rn }))
}

/// 精度を変える命令 (FCVTL・FCVTN・FCVTXN)。
///
/// # 契約
/// - 拒む: 無い組なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Fields) -> Option<Inst>)]
const fn resize(word: u32, fields: Fields) -> Option<Inst> {
    let Fields { scalar, second, rd, rn, .. } = fields;
    let double = flag(word, 22);
    let (narrow, wide) = if double { (Precision::Single, Precision::Double) } else { (Precision::Half, Precision::Single) };
    let count = if scalar {
        1
    } else if double {
        2
    } else {
        4
    };
    let (from, to, rounding) = match (flag(word, 12), second) {
        (true, false) if !scalar => (narrow, wide, None),
        (false, false) if !scalar => (wide, narrow, None),
        (false, true) if double => (wide, narrow, Some(Rounding::Odd)),
        _ => return None,
    };
    Some(Inst::Float(Float::Convert { from, to, rounding, count, high: fields.high(), rd, rn }))
}
