//! 要素ごとの整数の命令の実行。失敗しない。

use crate::bits::{low64, wide128};
use crate::inst::{AddSub, Lane, Second, Shape, Vector, VectorLogic};
use crate::simd::{binary, get, high_half, long, narrow, put, shift, splat, unary, widen, widened};
use crate::state::{Cpu, Vreg};

/// 要素を下から順に `element` で作った値。余りは 0。
///
/// # 契約
/// - 後: `shape` の要素が `element` の答えの下位で、上の余りが 0
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(Shape, F) -> u128)]
pub(super) fn build<F: FnMut(u32) -> u64>(shape: Shape, mut element: F) -> u128 {
    let mut value = 0;
    for index in 0..shape.count {
        value = put(value, shape.lane, index, element(index));
    }
    value
}

/// 二つ目のオペランドの、レジスタ全体の値。
///
/// # 契約
/// - 後: レジスタの値か、一つの要素で全てを埋めた値
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(&Cpu, Lane, Second) -> u128)]
pub(super) fn second(cpu: &Cpu, lane: Lane, rm: Second) -> u128 {
    match rm {
        Second::All(rm) => cpu.vector(rm),
        Second::One(rm, index) => splat(lane, get(cpu.vector(rm), lane, index)),
    }
}

/// 二つをつないだ並びの、`index` 番目の要素。
///
/// # 契約
/// - 後: 下の `count` 個は `low`、その上は `high` の要素
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(Shape, u128, u128, u32) -> u64)]
pub(super) const fn joined(shape: Shape, low: u128, high: u128, index: u32) -> u64 {
    match index.checked_sub(shape.count) {
        Some(index) => get(high, shape.lane, index),
        None => get(low, shape.lane, index),
    }
}

/// 狭い結果を書く。`high` なら上半分に書いて下半分を残し、でなければ上を 0 にする。
///
/// # 契約
/// - 後: `rd` の値
/// - 変える: cpu
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(&mut Cpu, Vreg, bool, u128))]
pub(super) fn set_narrow(cpu: &mut Cpu, rd: Vreg, high: bool, value: u128) {
    let value = if high { wide128(low64(cpu.vector(rd))) | value.wrapping_shl(64) } else { value };
    cpu.set_vector(rd, value);
}

/// 上半分を使うなら、上半分を下へ下ろした値。
///
/// # 契約
/// - 後: `high` なら上の 64 ビット、でなければ元の値
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(bool, u128) -> u128)]
pub(super) const fn half(high: bool, value: u128) -> u128 {
    if high { value.wrapping_shr(64) } else { value }
}

/// 書き込み先と二つのオペランドの、同じ位置の要素から作った値を `rd` に書く。
///
/// # 契約
/// - 後: `rd` の要素が、元の `rd`・`rn`・`rm` の要素での `op` の答え。上の余りは 0
/// - 変える: cpu
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(&mut Cpu, Shape, (Vreg, Vreg, Second), F))]
pub(super) fn lanewise<F: FnMut((u64, u64, u64)) -> u64>(cpu: &mut Cpu, shape: Shape, (rd, rn, rm): (Vreg, Vreg, Second), mut op: F) {
    let (d, n, m) = (cpu.vector(rd), cpu.vector(rn), second(cpu, shape.lane, rm));
    let of = |value, index| get(value, shape.lane, index);
    cpu.set_vector(rd, build(shape, |index| op((of(d, index), of(n, index), of(m, index)))));
}

/// 二つのオペランドをつないだ並びの、隣どうしの要素から作った値を `rd` に書く。
///
/// # 契約
/// - 後: `rd` の要素が、`rn` と `rm` をつないだ並びの隣どうしでの `op` の答え。上の余りは 0
/// - 変える: cpu
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(&mut Cpu, Shape, (Vreg, Vreg, Vreg), F))]
pub(super) fn pairwise<F: FnMut((u64, u64, u64)) -> u64>(cpu: &mut Cpu, shape: Shape, (rd, rn, rm): (Vreg, Vreg, Vreg), mut op: F) {
    let (n, m) = (cpu.vector(rn), cpu.vector(rm));
    let value = build(shape, |index| {
        let at = index.wrapping_mul(2);
        op((0, joined(shape, n, m, at), joined(shape, n, m, at.wrapping_add(1))))
    });
    cpu.set_vector(rd, value);
}

/// 命令を実行する (PC は変えない)。
///
/// # 契約
/// - 後: 書き込み先と FPSR の QC が命令の結果
/// - 変える: cpu
#[flux_rs::spec(fn(&mut Cpu, Vector))]
pub(super) fn execute(cpu: &mut Cpu, inst: Vector) {
    let mut status = cpu.status;
    match inst {
        Vector::Logic { op, shape, rd, rn, rm } => {
            let (d, n, m) = (cpu.vector(rd), cpu.vector(rn), cpu.vector(rm));
            let value = logic(op, d, n, m);
            cpu.set_vector(rd, build(shape, |index| get(value, shape.lane, index)));
        }
        Vector::Lanes { op, signed, shape, rd, rn, rm } => {
            lanewise(cpu, shape, (rd, rn, rm), |lanes| binary(op, signed, shape.lane, lanes, &mut status));
        }
        Vector::Pairs { op, signed, shape, rd, rn, rm } => {
            pairwise(cpu, shape, (rd, rn, rm), |pair| binary(op, signed, shape.lane, pair, &mut status));
        }
        Vector::Across { op, signed, shape, rd, rn } => {
            let n = cpu.vector(rn);
            let mut value = get(n, shape.lane, 0);
            for index in 1..shape.count {
                value = binary(op, signed, shape.lane, (0, value, get(n, shape.lane, index)), &mut status);
            }
            cpu.set_vector(rd, wide128(value));
        }
        Vector::AcrossLong { signed, shape, rd, rn } => {
            let n = cpu.vector(rn);
            let mut value = 0;
            for index in 0..shape.count {
                value = widened(AddSub::Add, signed, shape.lane, value, get(n, shape.lane, index));
            }
            cpu.set_vector(rd, wide128(value));
        }
        Vector::PairsLong { signed, accumulate, shape, rd, rn } => {
            let (d, n) = (cpu.vector(rd), cpu.vector(rn));
            let to = Shape { lane: shape.lane.doubled(), count: shape.count.wrapping_shr(1) };
            let value = build(to, |index| {
                let at = index.wrapping_mul(2);
                let base = if accumulate { get(d, to.lane, index) } else { 0 };
                let first = widened(AddSub::Add, signed, shape.lane, base, get(n, shape.lane, at));
                widened(AddSub::Add, signed, shape.lane, first, get(n, shape.lane, at.wrapping_add(1)))
            });
            cpu.set_vector(rd, value);
        }
        Vector::Unary { op, shape, rd, rn } => {
            let (d, n) = (cpu.vector(rd), cpu.vector(rn));
            let of = |value, index| get(value, shape.lane, index);
            let value = build(shape, |index| unary(op, shape.lane, of(d, index), of(n, index), &mut status));
            cpu.set_vector(rd, value);
        }
        Vector::Shift { op, amount, shape, rd, rn } => {
            let (d, n) = (cpu.vector(rd), cpu.vector(rn));
            let of = |value, index| get(value, shape.lane, index);
            let value = build(shape, |index| shift(op, amount, shape.lane, of(d, index), of(n, index), &mut status));
            cpu.set_vector(rd, value);
        }
        Vector::Narrow { saturate, round, amount, shape, high, rd, rn } => {
            let n = cpu.vector(rn);
            let of = |index| get(n, shape.lane.doubled(), index);
            let value = build(shape, |index| narrow(saturate, round, amount, shape.lane, of(index), &mut status));
            set_narrow(cpu, rd, high, value);
        }
        Vector::NarrowHigh { op, round, shape, high, rd, rn, rm } => {
            let (n, m) = (cpu.vector(rn), cpu.vector(rm));
            let of = |value, index| get(value, shape.lane.doubled(), index);
            let value = build(shape, |index| high_half(op, round, shape.lane, of(n, index), of(m, index)));
            set_narrow(cpu, rd, high, value);
        }
        Vector::Widen { signed, amount, shape, high, rd, rn } => {
            let n = half(high, cpu.vector(rn));
            let value = build(doubled(shape), |index| widen(signed, amount, shape.lane, get(n, shape.lane, index)));
            cpu.set_vector(rd, value);
        }
        Vector::Long { op, signed, shape, high, rd, rn, rm } => {
            let (d, n, m) = (cpu.vector(rd), half(high, cpu.vector(rn)), half(high, second(cpu, shape.lane, rm)));
            let to = doubled(shape);
            let of = |value, index| get(value, shape.lane, index);
            let value = build(to, |index| long(op, signed, shape.lane, (get(d, to.lane, index), of(n, index), of(m, index)), &mut status));
            cpu.set_vector(rd, value);
        }
        Vector::Wide { op, signed, shape, high, rd, rn, rm } => {
            let (n, m) = (cpu.vector(rn), half(high, cpu.vector(rm)));
            let to = doubled(shape);
            let value = build(to, |index| widened(op, signed, shape.lane, get(n, to.lane, index), get(m, shape.lane, index)));
            cpu.set_vector(rd, value);
        }
    }
    cpu.status = status;
}

/// 要素の幅を二倍にした形。
///
/// # 契約
/// - 後: 要素の数は同じで、幅が二倍
#[flux_rs::spec(fn(Shape) -> Shape)]
const fn doubled(shape: Shape) -> Shape {
    Shape { lane: shape.lane.doubled(), count: shape.count }
}

/// ビットごとの演算。`d` は書き込み先の元の値。
///
/// # 契約
/// - 後: 演算の値
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(VectorLogic, u128, u128, u128) -> u128)]
const fn logic(op: VectorLogic, d: u128, n: u128, m: u128) -> u128 {
    match op {
        VectorLogic::And => n & m,
        VectorLogic::AndNot => n & !m,
        VectorLogic::Or => n | m,
        VectorLogic::OrNot => n | !m,
        VectorLogic::Xor => n ^ m,
        VectorLogic::Select => (n & d) | (m & !d),
        VectorLogic::InsertTrue => (n & m) | (d & !m),
        VectorLogic::InsertFalse => (n & !m) | (d & m),
    }
}
