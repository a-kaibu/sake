//! 色の画素の計算の試験。

use proptest::prelude::*;

use super::encode::{Tie, color, depth, ones, raw, srgb};
use super::{Coding, bytes, fields, integral};

/// 画素の下のビットから、欄の値を取り出す。
fn split(format: u32, pixel: &[u8]) -> Vec<u32> {
    let mut word = [0; 16];
    word[..pixel.len()].copy_from_slice(pixel);
    let (word, mut at) = (u128::from_le_bytes(word), 0u32);
    fields(format)
        .unwrap()
        .iter()
        .map(|field| {
            let kept = u32::try_from((word >> at) & u128::from(ones(field.width))).unwrap();
            at = at.checked_add(field.width).unwrap();
            kept
        })
        .collect()
}

/// 欄の並びがある全ての形。
fn formats() -> impl Strategy<Value = u32> {
    prop::sample::select((0..0x100).filter(|format| fields(*format).is_some()).collect::<Vec<_>>())
}

#[test]
fn only_integer_formats_are_integral() {
    let found: Vec<u32> = (0..0x100).filter(|format| integral(*format)).collect();
    assert_eq!(found, [0x03, 0x04, 0x07, 0x08, 0x0C, 0x0E, 0x11, 0x12, 0x19, 0x1E, 0x20, 0x24, 0x26, 0x2A, 0x2B, 0x32, 0x34, 0x39, 0x3B, 0x3E, 0x40]);
}

proptest! {
    /// 整数の塗りつぶしは、欄ごとに値の下の桁を書く。
    #[test]
    fn raw_pixels_split_back(format in formats(), values: [u32; 4]) {
        let pixel = raw(format, values).unwrap();
        let fields = fields(format).unwrap();
        prop_assert_eq!(pixel.len(), bytes(fields));
        let kept: Vec<u32> = fields.iter().map(|field| field.channel.of(values) & ones(field.width)).collect();
        prop_assert_eq!(split(format, &pixel), kept);
    }

    /// 0 と 1 の色は、どの正規化した欄でも端の値になる。
    #[test]
    fn plain_colors_reach_the_ends(format in formats(), lit: [bool; 4]) {
        let pixel = color(format, lit.map(|lit| if lit { 1.0f32.to_bits() } else { 0 })).unwrap();
        for (field, found) in fields(format).unwrap().iter().zip(split(format, &pixel)) {
            let most = match field.coding {
                Coding::Unorm | Coding::Srgb => ones(field.width),
                Coding::Snorm => ones(field.width) >> 1,
                Coding::Uint | Coding::Sint => 1,
                Coding::Single | Coding::Half | Coding::Small | Coding::Unused => continue,
            };
            prop_assert_eq!(found, field.channel.of(lit.map(|lit| if lit { most } else { 0 })));
        }
    }

    /// 明るい値ほど、sRGB の値も小さくならない。
    #[test]
    fn brighter_values_stay_brighter(low in 0.0f32..1.0, high in 0.0f32..1.0) {
        prop_assume!(low <= high);
        prop_assert!(srgb(low.to_bits(), Tie::Up) <= srgb(high.to_bits(), Tie::Up));
    }

    /// 深さだけ、ステンシルだけの覆いを合わせると、両方の覆いになり、重ならない。
    #[test]
    fn depth_masks_split_the_pixel(format in prop::sample::select(vec![0x14, 0x28, 0x2D, 0x37]), value: u32, stencil: u32) {
        let mask = |flags| depth(format, flags, value, stencil).unwrap().1;
        for ((near, far), both) in mask(1).into_iter().zip(mask(2)).zip(mask(3)) {
            prop_assert!(near & far == 0 && near | far == both);
        }
    }
}
