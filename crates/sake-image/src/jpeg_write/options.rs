//! 書き出し方の選び方: 画質と色差の間引き。

use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_save::Save;

use crate::linear::whole;

/// IJG の画質 (1 から 100)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Quality(u8);

impl Default for Quality {
    /// Windows の WIC の既定の 90。
    fn default() -> Self {
        Quality(90)
    }
}

impl Quality {
    /// 画質の値。
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }

    /// 表の値に掛ける百分率 (IJG の jpeg_quality_scaling): 画質 50 より下は 5000/画質、上は 200-2*画質。
    pub(super) fn percent(self) -> i32 {
        let quality = i32::from(self.0);
        if quality < 50 { 5000_i32.checked_div(quality).absent(Absent::Unset, 5000) } else { 200_i32.saturating_sub(quality.saturating_mul(2)) }
    }

    /// libjpeg の `jpeg_set_quality` に渡す整数 `value` の画質。1 より下は 1、100 より上は 100。
    ///
    /// # 契約
    /// - 後: `value` を 1 から 100 に切った値 @test(sake_image::jpeg_write::tests::an_integer_quality_is_clamped)
    #[must_use]
    pub fn from_value(value: i32) -> Self {
        Quality(u8::clamped(value.clamp(1, 100)))
    }

    /// WIC の ImageQuality (0 から 1) の画質。単精度で 100 倍して切り捨て、1 に足りなければ 1。非数は 1。範囲の外は `None`。
    ///
    /// # 契約
    /// - 後: 返すのは 1 から 100 @test(sake_image::jpeg_write::tests::a_fraction_is_truncated_in_single_precision)
    #[must_use]
    pub fn from_fraction(fraction: f32) -> Option<Self> {
        if fraction.is_nan() {
            return Some(Quality(1));
        }
        if !(0.0..=1.0).contains(&fraction) {
            return None;
        }
        Some(Quality(u8::clamped(whole(f64::from(fraction * 100.0)).max(1))))
    }
}

/// 色差の間引き。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Sampling {
    /// 縦横半分 (4:2:0)。
    #[default]
    Quarter,
    /// 横半分 (4:2:2)。
    HalfWidth,
    /// 間引かない (4:4:4)。
    Full,
    /// 縦半分 (4:4:0)。
    HalfHeight,
}

impl Sampling {
    /// MCU の中の明るさのブロックの数 (横と縦)。
    #[must_use]
    pub const fn factors(self) -> [u32; 2] {
        match self {
            Sampling::Quarter => [2, 2],
            Sampling::HalfWidth => [2, 1],
            Sampling::Full => [1, 1],
            Sampling::HalfHeight => [1, 2],
        }
    }
}
