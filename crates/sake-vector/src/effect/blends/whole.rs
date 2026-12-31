//! 三つの色をまとめて混ぜる方法。

use sake_save::Save;

use super::{Colors, brightness};
use crate::real::Real;

/// 三つの色をまとめて混ぜる方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Whole {
    /// 暗い方の色。
    DarkerColor,
    /// 明るい方の色。
    LighterColor,
    /// 色相。
    Hue,
    /// 彩度。
    Saturation,
    /// カラー。
    Color,
    /// 輝度。
    Luminosity,
}

/// 明るさを保ったまま、色を 0 から 1 に収める。
fn clipped(color: [Real; 3]) -> [Real; 3] {
    let light = brightness(color);
    let [r, g, b] = color;
    let (low, high) = (r.smaller(g).smaller(b), r.larger(g).larger(b));
    let color = if low.below(Real::ZERO) { color.map(|value| light + (value - light) * light / (light - low)) } else { color };
    if Real::ONE.below(high) { color.map(|value| light + (value - light) * (Real::ONE - light) / (high - light)) } else { color }
}

/// `color` の明るさを `light` にした色。
fn lit(color: [Real; 3], light: Real) -> [Real; 3] {
    let change = light - brightness(color);
    clipped(color.map(|value| value + change))
}

/// 最も大きい色と最も小さい色の差。
fn spread(color: [Real; 3]) -> Real {
    let [r, g, b] = color;
    r.larger(g).larger(b) - r.smaller(g).smaller(b)
}

/// `color` の差を `wanted` にした色。
fn spaced(color: [Real; 3], wanted: Real) -> [Real; 3] {
    let [r, g, b] = color;
    let (low, high) = (r.smaller(g).smaller(b), r.larger(g).larger(b));
    if low.below(high) { color.map(|value| (value - low) * wanted / (high - low)) } else { [Real::ZERO; 3] }
}

impl Whole {
    /// D2D1_BLEND_MODE の番号の方法。
    pub(super) const fn of(number: u32) -> Option<Whole> {
        Some(match number {
            7 => Whole::DarkerColor,
            8 => Whole::LighterColor,
            20 => Whole::Hue,
            21 => Whole::Saturation,
            22 => Whole::Color,
            23 => Whole::Luminosity,
            _ => return None,
        })
    }

    /// 混ぜた色。
    pub(super) fn of_colors(self, Colors { base, source }: Colors) -> [Real; 3] {
        match self {
            Whole::DarkerColor if brightness(base).below(brightness(source)) => base,
            Whole::LighterColor if brightness(source).below(brightness(base)) => base,
            Whole::DarkerColor | Whole::LighterColor => source,
            Whole::Hue => lit(spaced(source, spread(base)), brightness(base)),
            Whole::Saturation => lit(spaced(base, spread(source)), brightness(base)),
            Whole::Color => lit(source, brightness(base)),
            Whole::Luminosity => lit(base, brightness(source)),
        }
    }
}
