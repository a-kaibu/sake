//! 一つの値の浮動小数点の命令の解読。

use super::{cond, reg, size};
use crate::bits::{field, field5, flag, ones, wide, wide128};
use crate::fp::{Extreme, Fixed, Precision, Rounding};
use crate::inst::{Arrange, Float, FloatOp, FloatUnary, Inst, Lane, Second, Shape};
use crate::state::{Nzcv, Size, Vreg};

/// ビット `low` からの 5 ビットが指す SIMD のレジスタ。
///
/// # 契約
/// - 後: 欄の番号のレジスタ
///
/// 篩型で絞らない: 語はビットの並びで、位置は 32 を法とする
#[flux_rs::spec(fn(u32, u32) -> Vreg)]
pub(super) const fn vreg(word: u32, low: u32) -> Vreg {
    Vreg::new(field5(word, low))
}

/// 形式の番号 (ビット 23 と 22) が表す形式。
///
/// # 契約
/// - 拒む: 2 は無いので `None`
/// - 後: 0 から順に単精度・倍精度・無し・半精度
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Precision>)]
const fn precision(word: u32) -> Option<Precision> {
    match field(word, 22, 2) {
        0 => Some(Precision::Single),
        1 => Some(Precision::Double),
        3 => Some(Precision::Half),
        _ => None,
    }
}

/// 丸め方の番号 (FPCR の RMode と同じ順)。
///
/// # 契約
/// - 後: 0 から順に、最も近い値・正の無限大へ・負の無限大へ・0 へ
///
/// 篩型で絞らない: 欄の値で、下位 2 ビットだけを読む
#[flux_rs::spec(fn(u32) -> Rounding)]
const fn rounding(bits: u32) -> Rounding {
    match bits % 4 {
        0 => Rounding::Nearest,
        1 => Rounding::Up,
        2 => Rounding::Down,
        _ => Rounding::Zero,
    }
}

/// 8 ビットの即値が表す浮動小数点の値。
///
/// # 契約
/// - 後: 符号・指数 3 ビット・仮数 4 ビットを広げた値のビット
///
/// 篩型で絞らない: ビットの並びで、下位 8 ビットだけを読む
#[flux_rs::spec(fn(Precision, u32) -> u64)]
pub(super) const fn immediate(precision: Precision, bits: u32) -> u64 {
    let sign = if flag(bits, 7) { precision.sign() } else { 0 };
    let fraction = precision.fraction();
    // 指数の欄: 上は 6 番目のビットの反転、続くビットは 6 番目のビット、下の 2 ビットは 5 番目と 4 番目。
    let repeated = precision.bits().wrapping_sub(fraction).wrapping_sub(4);
    let top = if flag(bits, 6) { ones(repeated) } else { 1u64.wrapping_shl(repeated) };
    let exponent = top.wrapping_shl(2) | wide(field(bits, 4, 2));
    sign | exponent.wrapping_shl(fraction) | wide(field(bits, 0, 4)).wrapping_shl(fraction.wrapping_sub(4))
}

/// 一つの値の浮動小数点の命令 (上から 2 から 4 番目のビットが 001 の群)。
///
/// # 契約
/// - 拒む: この CPU に無い命令なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Inst>)]
pub(super) const fn decode(word: u32) -> Option<Inst> {
    let Some(precision) = precision(word) else {
        // 128 ビットのレジスタの上半分と X レジスタの間の写し。
        return upper(word);
    };
    let half = matches!(precision, Precision::Half);
    let full = flag(word, 31);
    if flag(word, 24) {
        return if full || half { None } else { Some(Inst::Float(fused(word, precision))) };
    }
    if !flag(word, 21) {
        return if half { None } else { fixed(word, precision) };
    }
    if field(word, 10, 6) == 0 {
        return if half { None } else { integer(word, precision) };
    }
    if full {
        return None;
    }
    if field(word, 10, 5) == 0b1_0000 {
        return one(word, precision);
    }
    if half {
        return None;
    }
    let (rd, rn, rm) = (vreg(word, 0), vreg(word, 5), vreg(word, 16));
    let float = match field(word, 10, 2) {
        0 if field(word, 10, 4) == 0b1000 => return compare(word, precision),
        0 if field(word, 10, 3) == 0b100 && field(word, 5, 5) == 0 => {
            let value = wide128(immediate(precision, field(word, 13, 8)));
            return Some(Inst::Arrange(Arrange::Immediate { value, rd }));
        }
        1 => Float::ConditionalCompare {
            precision,
            signal: flag(word, 4),
            cond: cond(field(word, 12, 4)),
            rn,
            rm,
            otherwise: Nzcv::from_bits(word),
        },
        2 => {
            let op = match field(word, 12, 4) {
                0 => FloatOp::Mul,
                1 => FloatOp::Div,
                2 => FloatOp::Add,
                3 => FloatOp::Sub,
                4 => FloatOp::Extreme(Extreme { largest: true, number: false }),
                5 => FloatOp::Extreme(Extreme { largest: false, number: false }),
                6 => FloatOp::Extreme(Extreme { largest: true, number: true }),
                7 => FloatOp::Extreme(Extreme { largest: false, number: true }),
                8 => FloatOp::MulNegate,
                _ => return None,
            };
            Float::Lanes { op, precision, count: 1, rd, rn, rm: Second::All(rm) }
        }
        3 => Float::Select { precision, cond: cond(field(word, 12, 4)), rd, rn, rm },
        _ => return None,
    };
    Some(Inst::Float(float))
}

/// FMOV の、X レジスタと V レジスタの上半分の間の形。
///
/// # 契約
/// - 拒む: この形でなければ `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Inst>)]
const fn upper(word: u32) -> Option<Inst> {
    let arrange = match (field(word, 24, 8), field(word, 10, 12)) {
        (0b1001_1110, 0b1011_1000_0000) => Arrange::ToGpr { sign: None, lane: Lane::D, index: 1, rd: reg(word, 0), rn: vreg(word, 5) },
        (0b1001_1110, 0b1011_1100_0000) => Arrange::InsertGpr { lane: Lane::D, index: 1, rd: vreg(word, 0), rn: reg(word, 5) },
        _ => return None,
    };
    Some(Inst::Arrange(arrange))
}

/// 一度だけ丸める積和 (FMADD・FMSUB・FNMADD・FNMSUB)。
///
/// # 契約
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Precision) -> Float)]
const fn fused(word: u32, precision: Precision) -> Float {
    let (subtract, negate) = (flag(word, 15), flag(word, 21));
    Float::Fused {
        precision,
        negate_product: subtract != negate,
        negate_addend: negate,
        rd: vreg(word, 0),
        rn: vreg(word, 5),
        rm: vreg(word, 16),
        ra: vreg(word, 10),
    }
}

/// 汎用レジスタの固定小数点との変換。
///
/// # 契約
/// - 拒む: 無い組か、小数のビット数が幅を超えれば `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Precision) -> Option<Inst>)]
const fn fixed(word: u32, precision: Precision) -> Option<Inst> {
    let (size, scale) = (size(word), field(word, 10, 6));
    let fraction = 64u32.wrapping_sub(scale);
    if fraction > size.bits() {
        return None;
    }
    let form = Fixed { size, signed: !flag(word, 16), fraction };
    Some(Inst::Float(match (field(word, 19, 2), field(word, 17, 2)) {
        (0, 1) => Float::FromGpr { precision, from: form, rd: vreg(word, 0), rn: reg(word, 5) },
        (3, 0) => Float::ToGpr { precision, to: form, rounding: Rounding::Zero, rd: reg(word, 0), rn: vreg(word, 5) },
        _ => return None,
    }))
}

/// 汎用レジスタの整数との変換と、ビットのままの写し。
///
/// # 契約
/// - 拒む: 無い組なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Precision) -> Option<Inst>)]
const fn integer(word: u32, precision: Precision) -> Option<Inst> {
    let size = size(word);
    let form = Fixed { size, signed: !flag(word, 16), fraction: 0 };
    let lane = match (size, precision) {
        (Size::W, Precision::Single) => Some(Lane::S),
        (Size::X, Precision::Double) => Some(Lane::D),
        _ => None,
    };
    let float = match (field(word, 17, 2), field(word, 19, 2), lane) {
        (0, mode, _) => Float::ToGpr { precision, to: form, rounding: rounding(mode), rd: reg(word, 0), rn: vreg(word, 5) },
        (2, 0, _) => Float::ToGpr { precision, to: form, rounding: Rounding::Away, rd: reg(word, 0), rn: vreg(word, 5) },
        (1, 0, _) => Float::FromGpr { precision, from: form, rd: vreg(word, 0), rn: reg(word, 5) },
        (3, 0, Some(lane)) => {
            return Some(Inst::Arrange(if flag(word, 16) {
                Arrange::FromGpr { shape: Shape { lane, count: 1 }, rd: vreg(word, 0), rn: reg(word, 5) }
            } else {
                Arrange::ToGpr { sign: None, lane, index: 0, rd: reg(word, 0), rn: vreg(word, 5) }
            }));
        }
        _ => return None,
    };
    Some(Inst::Float(float))
}

/// オペランドが一つの演算と、精度の変換。
///
/// # 契約
/// - 拒む: 無い組なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Precision) -> Option<Inst>)]
const fn one(word: u32, precision: Precision) -> Option<Inst> {
    let (rd, rn, code) = (vreg(word, 0), vreg(word, 5), field(word, 15, 6));
    let to = match (code, precision) {
        (4, Precision::Half | Precision::Double) => Some(Precision::Single),
        (5, Precision::Half | Precision::Single) => Some(Precision::Double),
        (7, Precision::Single | Precision::Double) => Some(Precision::Half),
        _ => None,
    };
    if let Some(to) = to {
        return Some(Inst::Float(Float::Convert { from: precision, to, rounding: None, count: 1, high: false, rd, rn }));
    }
    if matches!(precision, Precision::Half) {
        return None;
    }
    let op = match code {
        0 => FloatUnary::Move,
        1 => FloatUnary::Abs,
        2 => FloatUnary::Neg,
        3 => FloatUnary::Root,
        8 => FloatUnary::Round { rounding: Some(Rounding::Nearest), exact: false },
        9 => FloatUnary::Round { rounding: Some(Rounding::Up), exact: false },
        10 => FloatUnary::Round { rounding: Some(Rounding::Down), exact: false },
        11 => FloatUnary::Round { rounding: Some(Rounding::Zero), exact: false },
        12 => FloatUnary::Round { rounding: Some(Rounding::Away), exact: false },
        14 => FloatUnary::Round { rounding: None, exact: true },
        15 => FloatUnary::Round { rounding: None, exact: false },
        _ => return None,
    };
    Some(Inst::Float(Float::Unary { op, precision, count: 1, rd, rn }))
}

/// 比べてフラグを決める命令 (FCMP・FCMPE)。
///
/// # 契約
/// - 拒む: 無い組か、0 と比べる形で二つ目の欄が埋まっていれば `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Precision) -> Option<Inst>)]
const fn compare(word: u32, precision: Precision) -> Option<Inst> {
    let zero = flag(word, 3);
    if field(word, 14, 2) != 0 || field(word, 0, 3) != 0 || (zero && field(word, 16, 5) != 0) {
        return None;
    }
    let rm = if zero { None } else { Some(vreg(word, 16)) };
    Some(Inst::Float(Float::Compare { precision, signal: flag(word, 4), rn: vreg(word, 5), rm }))
}
