//! 浮動小数点の命令の実行。失敗しない (起きた例外は FPSR に積もるだけである)。

use core::cmp::Ordering;

use super::vector::{build, half, lanewise, pairwise, set_narrow};
use crate::alu::holds;
use crate::fp::{self, Env, Precision};
use crate::inst::{Float, FloatOp, FloatUnary, Lane, Shape, ZeroTest};
use crate::simd::{get, mask};
use crate::state::{Cpu, Nzcv, Size};

/// 形式の幅の要素。
///
/// # 契約
/// - 後: 半精度なら H、単精度なら S、倍精度なら D
#[flux_rs::spec(fn(Precision) -> Lane)]
const fn lane_of(precision: Precision) -> Lane {
    match precision {
        Precision::Half => Lane::H,
        Precision::Single => Lane::S,
        Precision::Double => Lane::D,
    }
}

/// 命令を実行する (PC は変えない)。
///
/// # 契約
/// - 後: 書き込み先・フラグ・FPSR が命令の結果
/// - 変える: cpu
#[flux_rs::spec(fn(&mut Cpu, Float))]
pub(super) fn execute(cpu: &mut Cpu, inst: Float) {
    let mut env = Env { control: cpu.control, status: cpu.status };
    match inst {
        Float::Lanes { op, precision, count, rd, rn, rm } => {
            let shape = Shape { lane: lane_of(precision), count };
            lanewise(cpu, shape, (rd, rn, rm), |lanes| binary(op, precision, lanes, &mut env));
        }
        Float::Pairs { op, precision, count, rd, rn, rm } => {
            let shape = Shape { lane: lane_of(precision), count };
            pairwise(cpu, shape, (rd, rn, rm), |pair| binary(op, precision, pair, &mut env));
        }
        Float::Across { op, precision, count, rd, rn } => {
            let lane = lane_of(precision);
            let mut value = cpu.vector(rn);
            let mut left = count;
            while left > 1 {
                left = left.wrapping_shr(1);
                let whole = value;
                value = build(Shape { lane, count: left }, |index| {
                    let at = index.wrapping_mul(2);
                    binary(op, precision, (0, get(whole, lane, at), get(whole, lane, at.wrapping_add(1))), &mut env)
                });
            }
            cpu.set_vector(rd, value);
        }
        Float::Fused { precision, negate_product, negate_addend, rd, rn, rm, ra } => {
            let shape = Shape { lane: lane_of(precision), count: 1 };
            let of = |reg| get(cpu.vector(reg), shape.lane, 0);
            let sign = |negate| if negate { precision.sign() } else { 0 };
            let (addend, a) = (of(ra) ^ sign(negate_addend), of(rn) ^ sign(negate_product));
            let value = fp::multiply_add(precision, addend, a, of(rm), &mut env);
            cpu.set_vector(rd, u128::from(value));
        }
        Float::Unary { op, precision, count, rd, rn } => {
            let shape = Shape { lane: lane_of(precision), count };
            let n = cpu.vector(rn);
            let value = build(shape, |index| unary(op, precision, get(n, shape.lane, index), &mut env));
            cpu.set_vector(rd, value);
        }
        Float::Convert { from, to, rounding, count, high, rd, rn } => {
            let rounding = rounding.unwrap_or(env.control.rounding);
            let widens = to.bits() > from.bits();
            let n = half(high && widens, cpu.vector(rn));
            let shape = Shape { lane: lane_of(to), count };
            let value = build(shape, |index| fp::convert(from, to, get(n, lane_of(from), index), rounding, &mut env));
            set_narrow(cpu, rd, high && !widens, value);
        }
        Float::Compare { precision, signal, rn, rm } => {
            let of = |reg| get(cpu.vector(reg), lane_of(precision), 0);
            let order = fp::compare(precision, of(rn), rm.map_or(0, of), signal, &mut env);
            cpu.nzcv = flags(order);
        }
        Float::ConditionalCompare { precision, signal, cond, rn, rm, otherwise } => {
            let of = |reg| get(cpu.vector(reg), lane_of(precision), 0);
            cpu.nzcv = if holds(cond, cpu.nzcv) { flags(fp::compare(precision, of(rn), of(rm), signal, &mut env)) } else { otherwise };
        }
        Float::Select { precision, cond, rd, rn, rm } => {
            let chosen = if holds(cond, cpu.nzcv) { rn } else { rm };
            cpu.set_vector(rd, u128::from(get(cpu.vector(chosen), lane_of(precision), 0)));
        }
        Float::ToGpr { precision, to, rounding, rd, rn } => {
            let value = fp::to_fixed(precision, get(cpu.vector(rn), lane_of(precision), 0), to, rounding, &mut env);
            cpu.set(rd, Size::X, value);
        }
        Float::FromGpr { precision, from, rd, rn } => {
            let value = fp::from_fixed(precision, cpu.get(rn), from, &mut env);
            cpu.set_vector(rd, u128::from(value));
        }
    }
    cpu.status = env.status;
}

/// 比べた答えのフラグ。
///
/// # 契約
/// - 後: 小さければ N、等しければ Z と C、大きければ C、比べられなければ C と V
#[flux_rs::spec(fn(Option<Ordering>) -> Nzcv)]
const fn flags(order: Option<Ordering>) -> Nzcv {
    Nzcv::from_bits(match order {
        Some(Ordering::Less) => 0b1000,
        Some(Ordering::Equal) => 0b0110,
        Some(Ordering::Greater) => 0b0010,
        None => 0b0011,
    })
}

/// 要素ごとの演算。`d` は書き込み先の元の要素。
///
/// # 契約
/// - 後: 演算の値。起きた例外が積もる
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(FloatOp, Precision, (u64, u64, u64), &mut Env) -> u64)]
fn binary(op: FloatOp, precision: Precision, (d, n, m): (u64, u64, u64), env: &mut Env) -> u64 {
    let sign = precision.sign();
    let (positive_n, positive_m) = (n & !sign, m & !sign);
    match op {
        FloatOp::Add => fp::add(precision, n, m, false, env),
        FloatOp::Sub => fp::add(precision, n, m, true, env),
        FloatOp::Difference => fp::add(precision, n, m, true, env) & !sign,
        FloatOp::Mul => fp::multiply(precision, n, m, env),
        FloatOp::MulNegate => fp::multiply(precision, n, m, env) ^ sign,
        FloatOp::MulExtended => fp::multiply_extended(precision, n, m, env),
        FloatOp::Div => fp::divide(precision, n, m, env),
        FloatOp::Extreme(which) => fp::extreme(precision, which, n, m, env),
        FloatOp::MulAdd => fp::multiply_add(precision, d, n, m, env),
        FloatOp::MulSub => fp::multiply_add(precision, d, n ^ sign, m, env),
        FloatOp::ReciprocalStep => fp::step_reciprocal(precision, n, m, env),
        FloatOp::RootStep => fp::step_root(precision, n, m, env),
        FloatOp::Equal => mask(fp::compare(precision, n, m, false, env).is_some_and(Ordering::is_eq)),
        FloatOp::Greater => mask(fp::compare(precision, n, m, true, env).is_some_and(Ordering::is_gt)),
        FloatOp::GreaterEqual => mask(fp::compare(precision, n, m, true, env).is_some_and(Ordering::is_ge)),
        FloatOp::AbsGreater => mask(fp::compare(precision, positive_n, positive_m, true, env).is_some_and(Ordering::is_gt)),
        FloatOp::AbsGreaterEqual => mask(fp::compare(precision, positive_n, positive_m, true, env).is_some_and(Ordering::is_ge)),
    }
}

/// 一つの要素だけで決まる演算。
///
/// # 契約
/// - 後: 演算の値。起きた例外が積もる
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(FloatUnary, Precision, u64, &mut Env) -> u64)]
fn unary(op: FloatUnary, precision: Precision, n: u64, env: &mut Env) -> u64 {
    let sign = precision.sign();
    match op {
        FloatUnary::Move => n,
        FloatUnary::Abs => n & !sign,
        FloatUnary::Neg => n ^ sign,
        FloatUnary::Root => fp::root(precision, n, env),
        FloatUnary::Round { rounding, exact } => {
            fp::round_to_integral(precision, n, rounding.unwrap_or(env.control.rounding), exact, env)
        }
        FloatUnary::Reciprocal => fp::estimate_reciprocal(precision, n, env),
        FloatUnary::ReciprocalRoot => fp::estimate_root(precision, n, env),
        FloatUnary::ReciprocalExponent => fp::exponent_reciprocal(precision, n, env),
        FloatUnary::Compare(test) => {
            let order = fp::compare(precision, n, 0, test != ZeroTest::Equal, env);
            mask(order.is_some_and(|order| match test {
                ZeroTest::Greater => order.is_gt(),
                ZeroTest::GreaterEqual => order.is_ge(),
                ZeroTest::Equal => order.is_eq(),
                ZeroTest::LessEqual => order.is_le(),
                ZeroTest::Less => order.is_lt(),
            }))
        }
        FloatUnary::ToFixed(to, rounding) => fp::to_fixed(precision, n, to, rounding, env),
        FloatUnary::FromFixed(from) => fp::from_fixed(precision, n, from, env),
    }
}
