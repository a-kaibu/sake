//! 色ごとに混ぜる方法。

use sake_save::Save;

use super::Channel;
use crate::real::Real;

const TWO: Real = Real::of(2.0);

/// 色ごとに混ぜる方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Separate {
    /// 乗算。
    Multiply,
    /// スクリーン。
    Screen,
    /// 比較 (暗)。
    Darken,
    /// 比較 (明)。
    Lighten,
    /// 焼き込みカラー。
    ColorBurn,
    /// 焼き込み (リニア)。
    LinearBurn,
    /// 覆い焼きカラー。
    ColorDodge,
    /// 覆い焼き (リニア)。
    LinearDodge,
    /// オーバーレイ。
    Overlay,
    /// ソフトライト。
    SoftLight,
    /// ハードライト。
    HardLight,
    /// ビビッドライト。
    VividLight,
    /// リニアライト。
    LinearLight,
    /// ピンライト。
    PinLight,
    /// ハードミックス。
    HardMix,
    /// 差の絶対値。
    Difference,
    /// 除外。
    Exclusion,
    /// 減算。
    Subtract,
    /// 除算。
    Division,
}

impl Separate {
    /// D2D1_BLEND_MODE の番号の方法。
    pub(super) const fn of(number: u32) -> Option<Separate> {
        Some(match number {
            0 => Separate::Multiply,
            1 => Separate::Screen,
            2 => Separate::Darken,
            3 => Separate::Lighten,
            5 => Separate::ColorBurn,
            6 => Separate::LinearBurn,
            9 => Separate::ColorDodge,
            10 => Separate::LinearDodge,
            11 => Separate::Overlay,
            12 => Separate::SoftLight,
            13 => Separate::HardLight,
            14 => Separate::VividLight,
            15 => Separate::LinearLight,
            16 => Separate::PinLight,
            17 => Separate::HardMix,
            18 => Separate::Difference,
            19 => Separate::Exclusion,
            24 => Separate::Subtract,
            25 => Separate::Division,
            _ => return None,
        })
    }

    /// 一つの色を混ぜた値。0 から 1 に収める前の値。
    pub(super) fn of_channel(self, Channel { base, source }: Channel) -> Real {
        let (b, s) = (base, source);
        let (zero, one, half) = (Real::ZERO, Real::ONE, Real::HALF);
        match self {
            Separate::Multiply => b * s,
            Separate::Screen => b + s - b * s,
            Separate::Darken => b.smaller(s),
            Separate::Lighten => b.larger(s),
            Separate::ColorBurn => burned(Channel { base: b, source: s }),
            Separate::LinearBurn => b + s - one,
            Separate::ColorDodge => dodged(Channel { base: b, source: s }),
            Separate::LinearDodge => b + s,
            Separate::Overlay => hard(Channel { base: s, source: b }),
            Separate::SoftLight => soft(Channel { base: b, source: s }),
            Separate::HardLight => hard(Channel { base: b, source: s }),
            Separate::VividLight if s.at_most(half) => burned(Channel { base: b, source: TWO * s }),
            Separate::VividLight => dodged(Channel { base: b, source: TWO * s - one }),
            Separate::LinearLight => b + TWO * s - one,
            Separate::PinLight if s.at_most(half) => b.smaller(TWO * s),
            Separate::PinLight => b.larger(TWO * s - one),
            Separate::HardMix if one.at_most(b + s) => one,
            Separate::HardMix => zero,
            Separate::Difference => (b - s).abs(),
            Separate::Exclusion => b + s - TWO * b * s,
            Separate::Subtract => b - s,
            Separate::Division if s.at_most(zero) => one,
            Separate::Division => b / s,
        }
    }
}

fn burned(Channel { base, source }: Channel) -> Real {
    let one = Real::ONE;
    if one.at_most(base) {
        one
    } else if source.at_most(Real::ZERO) {
        Real::ZERO
    } else {
        Real::ZERO.larger(one - (one - base) / source)
    }
}

fn dodged(Channel { base, source }: Channel) -> Real {
    let one = Real::ONE;
    if base.at_most(Real::ZERO) {
        Real::ZERO
    } else if one.at_most(source) {
        one
    } else {
        one.smaller(base / (one - source))
    }
}

fn hard(Channel { base, source }: Channel) -> Real {
    let one = Real::ONE;
    if source.at_most(Real::HALF) { TWO * source * base } else { one - (one - base) * (one - (TWO * source - one)) }
}

fn soft(Channel { base, source }: Channel) -> Real {
    let one = Real::ONE;
    if source.at_most(Real::HALF) {
        return base - (one - TWO * source) * base * (one - base);
    }
    let lifted = if base.at_most(Real::of(0.25)) { ((Real::of(16.0) * base - Real::of(12.0)) * base + Real::of(4.0)) * base } else { base.root() };
    base + (TWO * source - one) * (lifted - base)
}
