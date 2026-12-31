//! 滑らかな形の、成分の倍率を掛けてある色の書き方 (kikizake の opengl の raster-mode-*・raster-open-*・line-smooth-blend-*、
//! Windows 実機)。

use sake_num::{Absent, OrAbsent};
use crate::blending::Modern;
use crate::frame::blend::{byte, factors};
use crate::frame::cells::largest;
use crate::names::{DestFactor, SourceFactor};
use crate::number::{narrow, octet, whole, wide, word};

/// 成分の倍率を掛けてある値 `value` の、`bits` ビットの成分。
///
/// # 契約
/// - 後: 切り捨てた整数の下位 `bits` ビット (0 より小さい値と、最も大きい値を超える値は回る) @test(thick_colors_wrap_around)
fn low_bits(value: f32, bits: u8) -> u8 {
    let [low, ..] = whole(f64::from(value)).to_le_bytes();
    low & largest(bits)
}

/// 混ぜない色 `color` の成分。`threshold` はディザの値。
///
/// # 契約
/// - 後: ディザの値か、8 ビットより少ない成分には半分を足して切り捨てた値 @test(thick_colors_wrap_around)
#[must_use]
pub(crate) fn stored_thick([red, green, blue, alpha]: [f32; 4], [red_bits, green_bits, blue_bits, alpha_bits]: [u8; 4], threshold: Option<f32>) -> [u8; 4] {
    let one = |value: f32, bits: u8| low_bits(value + threshold.absent(Absent::Omitted, if bits < 8 { 0.5 } else { 0.0 }), bits);
    [one(red, red_bits), one(green, green_bits), one(blue, blue_bits), one(alpha, alpha_bits)]
}

/// 成分の倍率を掛けた色の、最も近い整数。真ん中の値は偶数の側。無い成分は 0。
///
/// # 契約
/// - 後: 0 から成分の最も大きい値 @test(thick_colors_round_to_even)
pub(crate) fn nearest_thick(color: [f32; 4], bits: [u8; 4]) -> [u8; 4] {
    let [red, green, blue, alpha] = color.map(f32::round_ties_even);
    stored_thick([red, green, blue, alpha], bits, Some(0.0))
}

/// 混ぜる二つの色。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thick {
    /// 描く色。成分の倍率を掛けてある。
    pub source: [f32; 4],
    /// 面の成分。
    pub held: [u8; 4],
    /// 成分の倍率。
    pub scales: [f32; 4],
    /// 成分のビット数。
    pub bits: [u8; 4],
}

/// 混ぜた色。`add` は切り捨てる前に足す値。
///
/// # 契約
/// - 後: 単精度で混ぜて切り捨てた値。(SRC_ALPHA, ONE_MINUS_SRC_ALPHA) は回り、他は最も大きい値に止まる @test(thick_colors_are_blended_in_single_precision)
#[must_use]
pub(crate) fn blended_thick(blend: (SourceFactor, DestFactor), pair: Thick, add: f32) -> [u8; 4] {
    let ([red, green, blue, alpha], [held_red, held_green, held_blue, held_alpha]) = (pair.source, pair.held);
    let ([red_scale, green_scale, blue_scale, alpha_scale], [red_bits, green_bits, blue_bits, alpha_bits]) = (pair.scales, pair.bits);
    if blend == (SourceFactor::SrcAlpha, DestFactor::OneMinusSrcAlpha) {
        let share = alpha * (1.0 / alpha_scale);
        let over = |source: f32, held: u8, bits: u8, add: f32| low_bits(f32::from(held) * (1.0 - share) + source * share + add, bits);
        return [over(red, held_red, red_bits, add), over(green, held_green, green_bits, add), over(blue, held_blue, blue_bits, add), over(alpha, held_alpha, alpha_bits, 0.0)];
    }
    let unit = |value: f32, scale: f32| f64::from(value / scale);
    let (share, held_share) = (unit(alpha, alpha_scale), unit(f32::from(held_alpha), alpha_scale));
    let mix = |source: f32, held: u8, scale: f32, bits: u8| {
        let held = f32::from(held);
        let [first, second] = factors(blend, [unit(source, scale), share], [unit(held, scale), held_share]).map(narrow);
        let sum = (held * second + source * first + add).trunc();
        byte(sum.min(scale)) & largest(bits)
    };
    [mix(red, held_red, red_scale, red_bits), mix(green, held_green, green_scale, green_bits), mix(blue, held_blue, blue_scale, blue_bits), mix(alpha, held_alpha, alpha_scale, alpha_bits)]
}

/// 2.x の混ぜ方で混ぜた色。`source` は色の成分と、その倍率。`add` は切り捨てる前に足す値 (ディザの値。無ければ半分)。
///
/// # 契約
/// - 後: 0 から 1 で混ぜ、成分の最も大きい値を掛けて切り捨てた値。アルファの無い面のアルファは 1 として混ぜ、0 を返す @test(modern_blends_round_to_the_face)
#[must_use]
pub(crate) fn blended_modern((modern, classic): (&Modern, (SourceFactor, DestFactor)), [color, scales]: [[f32; 4]; 2], Cell { held: [held_red, held_green, held_blue], bits: [red_bits, green_bits, blue_bits] }: Cell, held_alpha: Option<u8>, add: Option<f32>) -> [u8; 4] {
    let [red, green, blue, alpha] = color;
    let [red_scale, green_scale, blue_scale, alpha_scale] = scales;
    let source = [red / red_scale, green / green_scale, blue / blue_scale, alpha / alpha_scale].map(|value| value.clamp(0.0, 1.0));
    let unit = |held: u8, bits: u8| f32::from(held) / f32::from(largest(bits).max(1));
    let held = [unit(held_red, red_bits), unit(held_green, green_bits), unit(held_blue, blue_bits), held_alpha.map(|held| unit(held, 8)).absent(Absent::NotFound, 1.0)];
    let [red, green, blue, alpha] = modern.mixed(classic, source, held);
    let add = add.absent(Absent::Omitted, 0.5);
    let stored = |value: f32, bits: u8| low_bits(value * f32::from(largest(bits)) + add, bits);
    [stored(red, red_bits), stored(green, green_bits), stored(blue, blue_bits), held_alpha.map(|_| stored(alpha, 8)).absent(Absent::NotFound, 0)]
}

/// 混ぜる先の画素。
#[derive(Clone, Copy, Debug)]
pub struct Cell {
    /// 面の赤・緑・青。
    pub held: [u8; 3],
    /// 赤・緑・青のビット数。
    pub bits: [u8; 3],
}

/// 重み `weight` で混ぜた色。色 `source` は成分の値。
///
/// # 契約
/// - 後: 8 ビットに広げて、重みを掛けた色と、残りの重みを掛けた面の色の和。(SRC_ALPHA, ONE) では面の色はそのままで、255 に止まる @test(weights_share_the_pixel)
#[must_use]
pub fn weighted((_, dest): (SourceFactor, DestFactor), [red, green, blue, _]: [f32; 4], weight: u8, Cell { held: [held_red, held_green, held_blue], bits: [red_bits, green_bits, blue_bits] }: Cell) -> [u8; 4] {
    let times = |weight: u8, value: u32| u32::from(weight).saturating_mul(value) >> 8;
    let one = |source: f32, held: u8, bits: u8| {
        let up = 8u32.saturating_sub(u32::from(bits));
        let source = times(weight, word(wide(f64::from(source * f32::from(1u16 << (up & 7))))));
        let held = u32::from(held) << (up & 7);
        let sum = if dest == DestFactor::One { held.saturating_add(source).min(255) } else { times(!weight, held).saturating_add(source) };
        octet(sum >> (up & 7))
    };
    [one(red, held_red, red_bits), one(green, held_green, green_bits), one(blue, held_blue, blue_bits), 0]
}

#[cfg(test)]
mod tests {
    use super::{Cell, Thick, blended_modern, blended_thick, nearest_thick, stored_thick, weighted};
    use crate::blending::{Equation, Modern};
    use crate::names::{DestFactor, SourceFactor};

    const EIGHT: [u8; 4] = [8, 8, 8, 0];

    #[test]
    fn modern_blends_round_to_the_face() {
        let subtract = Modern { color: Equation::Subtract, alpha: Equation::Subtract, ..Modern::START };
        let cell = Cell { held: [0, 255, 0], bits: [8, 8, 8] };
        let one = (SourceFactor::One, DestFactor::One);
        assert_eq!(blended_modern((&subtract, one), [[1.0, 0.0, 0.0, 1.0], [1.0; 4]], cell, None, None), [255, 0, 0, 0]);
        assert_eq!(blended_modern((&Modern::START, one), [[255.0, 0.0, 128.0, 0.0], [255.0; 4]], cell, Some(255), None), [255, 255, 128, 255]);
    }

    #[test]
    fn thick_colors_round_to_even() {
        assert_eq!(nearest_thick([63.5, 76.5, 229.5, 0.4], [8, 8, 8, 8]), [64, 76, 230, 0]);
        assert_eq!(nearest_thick([127.5, 20.1, 45.9, 255.0], [8, 8, 8, 0]), [128, 20, 46, 0]);
    }

    #[test]
    fn thick_colors_wrap_around() {
        assert_eq!(stored_thick([255.9, 256.0, 1.6, 9.0], EIGHT, None), [255, 0, 1, 0]);
        assert_eq!(stored_thick([-6.5, -0.5, 0.0, 0.0], EIGHT, None), [250, 0, 0, 0]);
        assert_eq!(stored_thick([30.5, 1.4, 1.6, 9.0], [5, 5, 5, 8], None), [31, 1, 2, 9]);
        assert_eq!(stored_thick([1.0, 1.4, 1.6, 9.0], [5, 5, 5, 0], Some(0.125)), [1, 1, 1, 0]);
    }

    #[test]
    fn thick_colors_are_blended_in_single_precision() {
        let pair = Thick { source: [200.0, 100.0, 0.0, 127.5], held: [100, 200, 50, 0], scales: [255.0; 4], bits: EIGHT };
        assert_eq!(blended_thick((SourceFactor::SrcAlpha, DestFactor::OneMinusSrcAlpha), pair, 0.0), [150, 150, 25, 0]);
        assert_eq!(blended_thick((SourceFactor::One, DestFactor::One), pair, 0.0), [255, 255, 50, 0]);
        assert_eq!(blended_thick((SourceFactor::SrcAlpha, DestFactor::Zero), Thick { bits: [8; 4], ..pair }, 0.0), [100, 50, 0, 63]);
    }

    #[test]
    fn weights_share_the_pixel() {
        let blend = (SourceFactor::SrcAlpha, DestFactor::OneMinusSrcAlpha);
        assert_eq!(weighted(blend, [255.0, 0.0, 128.0, 0.0], 64, Cell { held: [0, 255, 128], bits: [8; 3] }), [63, 190, 127, 0]);
        assert_eq!(weighted((SourceFactor::SrcAlpha, DestFactor::One), [255.0; 4], 64, Cell { held: [250, 0, 0], bits: [8; 3] }), [255, 63, 63, 0]);
        assert_eq!(weighted(blend, [31.0, 0.0, 0.0, 0.0], 255, Cell { held: [0, 31, 0], bits: [5; 3] }), [30, 0, 0, 0]);
    }
}
