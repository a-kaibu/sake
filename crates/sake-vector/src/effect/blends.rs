//! Blend エフェクトの画素。式は Windows 実機の画素 (guest/d2dtone.golden) の全てに合う。

use sake_save::Save;

use super::colors::Pair;
use super::tones::{unit, weighed};
use super::zipped;
use crate::blend::{byte, share};
use crate::image::{Image, Pixel};
use crate::real::Real;

mod separate;
#[cfg(test)]
mod tests;
mod whole;

use separate::Separate;
use whole::Whole;

/// 混ぜ方 (D2D1_BLEND_MODE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Blend {
    /// 色ごとに混ぜる。
    Separate(Separate),
    /// 三つの色をまとめて混ぜる。
    Whole(Whole),
}

impl Blend {
    /// 既定の乗算。
    pub const MULTIPLY: Blend = Blend::Separate(Separate::Multiply);

    /// D2D1_BLEND_MODE の番号の混ぜ方。測っていない DISSOLVE (4) と知らない番号は `None`。
    ///
    /// # 契約
    /// - 後: 0 から 25 の 4 以外だけがある @test(sake_vector::effect::blends::tests::modes_are_numbered)
    #[must_use]
    pub const fn of(number: u32) -> Option<Blend> {
        match number {
            0..=3 | 5 | 6 | 9..=19 | 24 | 25 => match Separate::of(number) {
                Some(mode) => Some(Blend::Separate(mode)),
                None => None,
            },
            _ => match Whole::of(number) {
                Some(mode) => Some(Blend::Whole(mode)),
                None => None,
            },
        }
    }

    /// 透けを掛けた下の画素 `below` に上の画素 `above` を混ぜた画素。混ぜる色は透けで割ってから計算して 0 から 1 に収め、
    /// 両方が覆う所に使う。
    ///
    /// # 契約
    /// - 後: 透けは source-over の透け。上が透けた黒なら下のまま、下が透けた黒なら上のまま @test(sake_vector::effect::blends::tests::a_clear_side_keeps_the_other)
    #[must_use]
    pub fn mixed(self, Layers { below, above }: Layers) -> Pixel {
        let parts = |pixel: Pixel| {
            let [blue, green, red, alpha] = pixel.map(unit);
            let straight = [red, green, blue].map(|held| if alpha.is_zero() { Real::ZERO } else { held / alpha });
            ([red, green, blue], alpha, straight)
        };
        let ((under, held, base), (over, cover, source)) = (parts(below), parts(above));
        let blended = match self {
            Blend::Separate(mode) => {
                let [r, g, b] = base;
                let [x, y, z] = source;
                [mode.of_channel(Channel { base: r, source: x }), mode.of_channel(Channel { base: g, source: y }), mode.of_channel(Channel { base: b, source: z })]
            }
            Blend::Whole(mode) => mode.of_colors(Colors { base, source }),
        };
        let mut made = [Real::ZERO; 3];
        for (((made, under), over), blended) in made.iter_mut().zip(under).zip(over).zip(blended) {
            *made = (Real::ONE - held) * over + (Real::ONE - cover) * under + cover * held * share(blended);
        }
        let [red, green, blue] = made.map(|value| byte(share(value)));
        [blue, green, red, byte(share(cover + held - cover * held))]
    }
}

/// 混ぜる二つの画素。
#[derive(Clone, Copy, Debug)]
pub struct Layers {
    /// 下 (入力 0)。
    pub below: Pixel,
    /// 上 (入力 1)。
    pub above: Pixel,
}

/// 透けで割った一つの色。
#[derive(Clone, Copy, Debug)]
pub struct Channel {
    /// 下の色。
    pub base: Real,
    /// 上の色。
    pub source: Real,
}

/// 透けで割った赤、緑、青。
#[derive(Clone, Copy, Debug)]
pub struct Colors {
    /// 下の色。
    pub base: [Real; 3],
    /// 上の色。
    pub source: [Real; 3],
}

/// 同じ大きさの二つの画を画素ごとに混ぜた画。大きさの違う入力は測っていないので `None`。
///
/// # 契約
/// - 後: 画素ごとに [`Blend::mixed`]、大きさが違えば無し @test(sake_vector::effect::blends::tests::images_are_blended_pixel_by_pixel) @test(sake::guests d2dtone::the_default_host_matches_windows)
#[must_use]
pub fn blended(mode: Blend, pair: Pair<'_>) -> Option<Image> {
    zipped(pair, |below, above| mode.mixed(Layers { below, above }))
}

/// 灰色の明るさ。色をまとめて混ぜる方法が使う。
fn brightness(color: [Real; 3]) -> Real {
    weighed([Real::of(0.3), Real::of(0.59), Real::of(0.11)], color)
}
