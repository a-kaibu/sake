//! ぼかしの重み。

use sake_num::narrow;
use sake_num::{Absent, OrAbsent as _};
use sake_vector::real::Real;

/// 畳み込みの重み。
#[derive(Debug)]
pub(super) struct Kernel {
    /// 縮める段数 (2 の冪の指数)。
    pub(super) shift: u32,
    /// `table[k][v]` は値 `v` の画素の、中心から `k` 離れた重みの積 (小数 8 ビット)。中心の重みは半分。
    pub(super) table: Vec<[u32; 256]>,
}

/// 縮める段数の最大。
const MOST_SHIFT: u32 = 8;
/// 重みの指数の定数 (1.4 / 半径)。
const FALL: f32 = 1.4;
/// 表の値を作る固定小数の桁 (2^18)。
const FINE: f32 = 262_144.0;

impl Kernel {
    /// 半径 `radius` の重み。
    pub(super) fn of(radius: f32) -> Kernel {
        let shift = shift_of(radius);
        let small = radius / f32::from(1_u16 << shift);
        let step = FALL / small;
        let mut weights = Vec::new();
        let (mut at, mut sum) = (0.0_f32, 0.0_f32);
        for index in 0..=half_of(small) {
            let weight = narrow(libm::exp(f64::from(-(at * at))));
            weights.push(weight);
            sum += if index == 0 { weight } else { 2.0 * weight };
            at += step;
        }
        let norm = 1.0 / sum;
        let table = weights.iter().enumerate().map(|(index, &weight)| {
            let weight = weight * norm;
            let weight = if index == 0 { weight * 0.5 } else { weight };
            row_of(weight)
        }).collect();
        Kernel { shift, table }
    }

    /// 縮めてから畳み込むか。
    pub(super) const fn shrinks(&self) -> bool {
        self.shift != 0
    }

    /// 中心から片側の重みの数。
    pub(super) const fn half(&self) -> usize {
        self.table.len().saturating_sub(1)
    }
}

/// 半径 1 以上なら、半径の 10 分の 1 の 2 を底とする対数の切り捨て (0 以上 [`MOST_SHIFT`] 以下)。
fn shift_of(radius: f32) -> u32 {
    if radius < 1.0 {
        return 0;
    }
    let tenth = radius * 0.1;
    let power = narrow((libm::log(f64::from(tenth)) / std::f64::consts::LN_2).max(0.0));
    whole(power).min(MOST_SHIFT)
}

/// 縮めた半径の切り上げ。
fn half_of(radius: f32) -> u32 {
    Real::of(-radius).floored().saturating_neg().cast_unsigned()
}

/// 0 以上の値の整数の部分。半径は 256 以下なので小さい。
fn whole(value: f32) -> u32 {
    Real::of(value).floored().cast_unsigned()
}

/// 重み `weight` の、0 から 255 の値ごとの積。
fn row_of(weight: f32) -> [u32; 256] {
    std::array::from_fn(|value| {
        let value = u8::try_from(value).ok().absent(Absent::OutOfRange, u8::MAX);
        (whole(f32::from(value) * weight * FINE).wrapping_add(512)) >> 10
    })
}
