//! 網かけの性質。

use super::smooth::{Tones, smoothed};
use super::{Channels, tone, white};
use proptest::prelude::*;
use sake_geom::{Point, Size};
use sake_raster::color::Rgb;

/// 端の値が多く混ざる明るさ。
fn byte() -> impl Strategy<Value = u8> {
    prop_oneof![Just(0), Just(1), Just(254), Just(255), any::<u8>()]
}

fn colour() -> impl Strategy<Value = Rgb> {
    (byte(), byte(), byte()).prop_map(|(red, green, blue)| Rgb { red, green, blue })
}

/// 明るさ `level` の面で、16x16 の一区画のうち白くなる画素の数。
fn whites(level: u8, left: u32, top: u32) -> usize {
    (0..16).flat_map(|y| (0..16).map(move |x| (x, y))).filter(|&(x, y)| white(level, Point { x: left.saturating_add(x), y: top.saturating_add(y) })).count()
}

/// 1 から 12 画素四方の模様と、暗い方が明るい方以下の二つの明るさ。
fn pattern() -> impl Strategy<Value = (usize, usize, Vec<bool>, Tones)> {
    (1usize..=12, 1usize..=12, byte(), byte()).prop_flat_map(|(width, height, one, two)| {
        let tones = Tones { dark: one.min(two), light: one.max(two) };
        proptest::collection::vec(any::<bool>(), width.saturating_mul(height)).prop_map(move |lit| (width, height, lit, tones))
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 16x16 の区画の白の数は、切り出す位置が 16 の倍数ずつ違っても同じで、明るいほど減らない。
    #[test]
    fn a_brighter_level_never_has_fewer_white_pixels(low in byte(), high in byte(), column in 0u32..1000, row in 0u32..1000) {
        let (low, high) = (low.min(high), low.max(high));
        let (left, top) = (column.saturating_mul(16), row.saturating_mul(16));
        prop_assert!(whites(low, left, top) <= whites(high, left, top));
        prop_assert_eq!(whites(low, left, top), whites(low, 0, 0));
    }

    /// 持たない下の桁が違う色は、同じ明るさになる。
    #[test]
    fn bits_a_format_does_not_hold_change_nothing(color in colour(), noise in (0u8..8, 0u8..4, 0u8..8)) {
        let low = |green: u8| Rgb { red: color.red & 0xF8, green: color.green & green, blue: color.blue & 0xF8 };
        let noisy = |green: u8, spread: u8| {
            let kept = low(green);
            Rgb { red: kept.red | noise.0, green: kept.green | (spread & !green), blue: kept.blue | noise.2 }
        };
        prop_assert_eq!(tone(noisy(0xF8, noise.1.saturating_mul(2)), Channels::Rgb555), tone(low(0xF8), Channels::Full));
        prop_assert_eq!(tone(noisy(0xFC, noise.1), Channels::Rgb565), tone(low(0xFC), Channels::Full));
    }

    /// ならしは画素の数を変えず、どの画素も二つの明るさの間で、暗い画素は暗いままか中間になる。
    #[test]
    fn smoothing_stays_between_the_two_tones((width, height, lit, tones) in pattern()) {
        let levels = smoothed(&lit, Size { width, height }, tones);
        prop_assert_eq!(levels.len(), lit.len());
        for (level, lit) in levels.iter().zip(&lit) {
            prop_assert!(tones.dark <= *level && *level <= tones.light);
            prop_assert!(*lit || *level == tones.dark || *level == tones.dark.midpoint(tones.light).saturating_add((tones.dark ^ tones.light) & 1));
        }
    }

    /// 斜めに同じ (市松の) 2x2 が一つも無い模様は、ならしても変わらない。
    #[test]
    fn a_pattern_without_a_checkered_square_is_left_alone(column in proptest::collection::vec(any::<bool>(), 1..12), height in 1usize..12, tones in (byte(), byte())) {
        let tones = Tones { dark: tones.0.min(tones.1), light: tones.0.max(tones.1) };
        // 縦の縞は、どの 2x2 も上下が同じ色。
        let lit: Vec<bool> = (0..height).flat_map(|_| column.iter().copied()).collect();
        let plain: Vec<u8> = lit.iter().map(|&lit| if lit { tones.light } else { tones.dark }).collect();
        prop_assert_eq!(smoothed(&lit, Size { width: column.len(), height }, tones), plain);
    }
}

/// 黒の面に白い画素は無く、白の面は全ての画素が白い。
#[test]
fn black_has_no_white_pixel_and_white_has_no_black_one() {
    assert_eq!((whites(0, 0, 0), whites(255, 0, 0)), (0, 256));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 暗い地の中で、片方の向きにだけ続く 2 画素幅の市松の帯は、横でも縦でも帯の全体が中間になる。
    #[test]
    fn a_checkered_band_in_one_direction_becomes_the_middle(long in 3usize..12, across in any::<bool>()) {
        let tones = Tones { dark: 10, light: 201 };
        let (width, height) = if across { (long, 4) } else { (4, long) };
        let cells: Vec<(usize, usize)> = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).collect();
        let band = |(x, y): (usize, usize)| (1..3).contains(&if across { y } else { x });
        let lit: Vec<bool> = cells.iter().map(|&(x, y)| band((x, y)) && (x ^ y) & 1 == 0).collect();
        let expected: Vec<u8> = cells.iter().map(|&cell| if band(cell) { 106 } else { 10 }).collect();
        prop_assert_eq!(smoothed(&lit, Size { width, height }, tones), expected);
    }
}
