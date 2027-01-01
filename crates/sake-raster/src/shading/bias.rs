//! 深さの偏り (D3D11_RASTERIZER_DESC の DepthBias・DepthBiasClamp・SlopeScaledDepthBias)。
//!
//! CI の Windows の描画装置の規則 (guest/d3d11bias.golden):
//! - 偏りは、整数の偏り × 最小の刻み + 傾きの偏り × 深さの傾き (横と縦の大きい方)。上限が正ならそれより大きくせず、負なら小さくしない。
//! - 最小の刻みは、24 ビットと 16 ビットの整数の深さでは 2^-24 と 2^-16。単精度の深さと、深さを結び付けない描画では、
//!   切った後の三角形の一番深い頂点の指数から 23 を引いた 2 の冪。
//! - 偏りは位置の深さに足すので、画素シェーダーが読む SV_Position にも現れる。画素シェーダーが書く深さには掛からない。

use sake_save::Save;
use crate::single::nearest_f32;

/// 整数の偏り 1 の刻みの決め方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Step {
    /// 三角形の一番深い頂点の指数による (単精度の深さか、深さが無い)。
    #[default]
    Floating,
    /// 24 ビットの整数の深さ。
    Fine,
    /// 16 ビットの整数の深さ。
    Coarse,
}

/// 深さの偏り。
#[derive(Clone, Copy, Debug, Default, PartialEq, Save)]
pub struct Bias {
    /// DepthBias。
    pub units: i32,
    /// DepthBiasClamp。
    pub clamp: f32,
    /// SlopeScaledDepthBias。
    pub slope: f32,
    /// 刻み。
    pub step: Step,
}

impl Bias {
    /// 一番深い頂点が `deepest` で、右と下の 1 画素で深さが `across`・`down` 変わる三角形の深さに足す値。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の値。偏りが無ければ 0 @test(the_bias_follows_the_measured_rule) @test(sake::guests d3d11bias::the_default_host_matches_windows)
    #[must_use]
    pub fn amount(&self, deepest: f32, [across, down]: [f32; 2]) -> f32 {
        let unit = match self.step {
            // 指数の欄だけを 23 下げた値は、2 の (指数 − 23) 乗。
            Step::Floating => f32::from_bits((deepest.to_bits() & 0x7F80_0000).saturating_sub(23 << 23)),
            Step::Fine => f32::from_bits((127 - 24) << 23),
            Step::Coarse => f32::from_bits((127 - 16) << 23),
        };
        let made = nearest_f32(i64::from(self.units)) * unit + self.slope * across.abs().max(down.abs());
        if self.clamp > 0.0 {
            made.min(self.clamp)
        } else if self.clamp < 0.0 {
            made.max(self.clamp)
        } else {
            made
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Bias, Step};
    use proptest::prelude::{any, prop_assert, proptest};

    proptest! {
        /// 上限の符号の側へは上限を超えず、偏りが全て 0 なら何も足さない。
        #[test]
        fn the_bias_follows_the_measured_rule(units in any::<i32>(), clamp in -1.0f32..1.0, slope in -4.0f32..4.0, deepest in 0.0f32..1.0) {
            for step in [Step::Floating, Step::Fine, Step::Coarse] {
                let made = Bias { units, clamp, slope, step }.amount(deepest, [0.25, -0.5]);
                prop_assert!(clamp <= 0.0 || made <= clamp);
                prop_assert!(clamp >= 0.0 || made >= clamp);
                let none = Bias { units: 0, clamp, slope: 0.0, step }.amount(deepest, [0.25, -0.5]);
                prop_assert!(none == 0.0);
            }
        }
    }
}
