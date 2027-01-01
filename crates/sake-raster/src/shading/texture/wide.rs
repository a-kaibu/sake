//! 8 ビットより広い形と sRGB の形のテクセルを、単精度の四つの要素にする。
//!
//! 答えは CI の Windows の描画装置で測った (guest/d3d11texels.golden): sRGB の値は [`shrink`] の表の単精度で、混ぜは線形の値を単精度で行う。
//! 有限でない値と非正規化数は、ビットをそのまま広げる。

use super::super::math;
use crate::texel::shrink;
use sake_num::{Absent, OrAbsent as _};

/// 広い形のテクセルの並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub enum Wide {
    /// 赤・緑・青が sRGB の 8 ビット、アルファは 8 ビット。
    SrgbRgba,
    /// 青・緑・赤が sRGB の 8 ビット、アルファは 8 ビット。
    SrgbBgra,
    /// 10 ビットが三つと 2 ビットのアルファ。
    Ten,
    /// 指数を持つ 11・11・10 ビットの赤・緑・青 (R11G11B10_FLOAT)。
    Eleven,
    /// 赤だけの 16 ビット。
    Word1,
    /// 赤と緑の 16 ビット。
    Word2,
    /// 四つの 16 ビット。
    Word4,
    /// 赤だけの半精度。
    Half1,
    /// 赤と緑の半精度。
    Half2,
    /// 四つの半精度。
    Half4,
    /// 赤だけの単精度。
    Single1,
    /// 赤と緑の単精度。
    Single2,
    /// 四つの単精度。
    Single4,
    /// 下の 24 ビットが赤の深さ (R24_UNORM_X8_TYPELESS)。
    Deep24,
    /// 8 バイトの先頭の単精度が赤の深さ (R32_FLOAT_X8X24_TYPELESS)。
    DeepSingle,
}

/// sRGB の値の線形の値。
///
/// # 契約
/// - 後: 測った表の値 ([`shrink::linear`]) @test(srgb_values_rise_from_nothing_to_one)
fn linear(value: u8) -> f32 {
    shrink::linear(u32::from(value)).absent(Absent::PastEnd, 0.0)
}

/// 半精度のビットの単精度。
///
/// # 契約
/// - 後: 同じ値。非数は仮数を上へ詰める @test(every_half_keeps_its_value)
pub(in crate::shading) fn half(bits: u16) -> f32 {
    let sign = u32::from(bits & 0x8000) << 16;
    let power = u32::from(bits >> 10 & 31);
    let rest = u32::from(bits & 0x3FF);
    f32::from_bits(match power {
        0 => {
            // 非正規化数は 2^-24 が一つ分。
            let size = math::from_int(i32::from(bits & 0x3FF)) * f32::from_bits(0x3380_0000);
            sign | size.to_bits()
        }
        31 => sign | 0x7F80_0000 | rest << 13,
        _ => sign | power.saturating_add(112) << 23 | rest << 13,
    })
}

impl Wide {
    /// 一つのテクセルのバイト数。
    ///
    /// # 契約
    /// - 後: 1 から 16 @test(every_wide_form_reads_its_own_bytes)
    #[must_use]
    pub const fn size(self) -> usize {
        match self {
            Wide::Half1 | Wide::Word1 => 2,
            Wide::SrgbRgba | Wide::SrgbBgra | Wide::Ten | Wide::Eleven | Wide::Word2 | Wide::Half2 | Wide::Single1 | Wide::Deep24 => 4,
            Wide::Word4 | Wide::Half4 | Wide::Single2 | Wide::DeepSingle => 8,
            Wide::Single4 => 16,
        }
    }

    /// テクセルが持つ要素 (赤・緑・青・アルファ)。
    ///
    /// # 契約
    /// - 後: 持たない要素は 0・0・0・1 になる @test(every_wide_form_reads_its_own_bytes)
    pub(super) const fn present(self) -> [bool; 4] {
        match self {
            Wide::Word1 | Wide::Half1 | Wide::Single1 | Wide::Deep24 | Wide::DeepSingle => [true, false, false, false],
            Wide::Word2 | Wide::Half2 | Wide::Single2 => [true, true, false, false],
            Wide::Eleven => [true, true, true, false],
            Wide::SrgbRgba | Wide::SrgbBgra | Wide::Ten | Wide::Word4 | Wide::Half4 | Wide::Single4 => [true; 4],
        }
    }

    /// テクセルの先頭 [`Wide::size`] バイトを持つ `raw` の値。
    ///
    /// # 契約
    /// - 後: 持たない要素は 0・0・0・1 @test(every_wide_form_reads_its_own_bytes) @test(sake::guests d3d11texels::the_default_host_matches_windows)
    #[must_use]
    pub fn read(self, raw: [u8; 16]) -> [f32; 4] {
        let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = raw;
        let words = [[a, b], [c, d], [e, f], [g, h]].map(u16::from_le_bytes);
        let singles = [[a, b, c, d], [e, f, g, h], [i, j, k, l], [m, n, o, p]].map(f32::from_le_bytes);
        let unit = |byte: u8| f32::from(byte) / 255.0;
        let all = match self {
            Wide::SrgbRgba => [linear(a), linear(b), linear(c), unit(d)],
            Wide::SrgbBgra => [linear(c), linear(b), linear(a), unit(d)],
            Wide::Ten => {
                let word = u32::from_le_bytes([a, b, c, d]);
                let part = |from: u32| math::from_int(i32::from(math::short(i64::from(word >> from & 0x3FF)))) / 1023.0;
                [part(0), part(10), part(20), math::from_int(i32::from(math::short(i64::from(word >> 30)))) / 3.0]
            }
            Wide::Eleven => {
                let word = u32::from_le_bytes([a, b, c, d]);
                // 符号の無い半精度の、仮数の短い形。
                let part = |from: u32, width: u32| {
                    let bits = word.unbounded_shr(from) & 1u32.unbounded_shl(width.wrapping_add(5)).wrapping_sub(1);
                    half(math::short(i64::from(bits.unbounded_shl(10u32.wrapping_sub(width)))))
                };
                [part(0, 6), part(11, 6), part(22, 5), 1.0]
            }
            Wide::Word1 | Wide::Word2 | Wide::Word4 => words.map(|word| f32::from(word) / 65_535.0),
            Wide::Half1 | Wide::Half2 | Wide::Half4 => {
                let [first, second, third, fourth] = words;
                [half(first), half(second), half(third), half(fourth)]
            }
            Wide::Single1 | Wide::Single2 | Wide::Single4 | Wide::DeepSingle => singles,
            Wide::Deep24 => {
                let value = math::from_int(i32::from_le_bytes([a, b, c, 0]));
                [value / 16_777_215.0, 0.0, 0.0, 1.0]
            }
        };
        filled(self.present(), all)
    }
}

/// 持たない要素を 0・0・0・1 にした値。
///
/// # 契約
/// - 後: `present` の要素はそのまま @test(every_wide_form_reads_its_own_bytes)
pub(super) fn filled(present: [bool; 4], mut values: [f32; 4]) -> [f32; 4] {
    for ((value, present), missing) in values.iter_mut().zip(present).zip([0.0, 0.0, 0.0, 1.0]) {
        if !present {
            *value = missing;
        }
    }
    values
}

#[cfg(test)]
#[path = "wide/tests.rs"]
mod tests;
