//! 性質の試験の入力と比べ方。

use proptest::prelude::*;
use sake_cpu::ieee::Mode;
use sake_float::{Floats, Single};

use crate::matrix::Matrix;

/// Windows の既定の制御語 (倍精度・最も近い値へ丸める)。
pub fn floats() -> Floats {
    Floats::new(Mode::NEAREST, 0x027F)
}

/// 件数。PR を出す前の一度だけ 15 万件まで書き換えて走らせる。
pub fn config() -> ProptestConfig {
    ProptestConfig { cases: 500, ..ProptestConfig::default() }
}

/// 小さな整数。行列の積や内積が単精度で丸めなしに計算できる大きさなので、整数の計算と比べられる。
pub fn small() -> impl Strategy<Value = i16> {
    prop_oneof![Just(0), Just(1), Just(-1), -64i16..=64]
}

/// 0 でない小さな数。
pub fn part() -> impl Strategy<Value = f32> {
    (-64i16..=64).prop_map(|value| f32::from(value) / 16.0)
}

pub fn single(value: f32) -> Single {
    floats().single(value.to_bits())
}

pub fn singles<const N: usize>(values: [f32; N]) -> [Single; N] {
    values.map(single)
}

pub fn matrix(rows: [[i16; 4]; 4]) -> Matrix {
    rows.map(|row| row.map(|value| single(f32::from(value))))
}

pub fn value(single: Single) -> f32 {
    f32::from_bits(single.bits())
}

pub fn values<const N: usize>(singles: [Single; N]) -> [f32; N] {
    singles.map(value)
}

pub fn rows(matrix: Matrix) -> [[f32; 4]; 4] {
    matrix.map(values)
}

/// 差が、大きさ 1 の値の丸めの誤りの範囲にあるか。
pub fn close(a: f32, b: f32, within: f32) -> bool {
    (a - b).abs() <= within * (1.0 + a.abs().max(b.abs()))
}

pub fn all_close<const N: usize>(a: [f32; N], b: [f32; N], within: f32) -> bool {
    a.into_iter().zip(b).all(|(a, b)| close(a, b, within))
}

pub fn matrices_close(a: Matrix, b: Matrix, within: f32) -> bool {
    rows(a).into_iter().zip(rows(b)).all(|(a, b)| all_close(a, b, within))
}
