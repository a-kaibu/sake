//! ClearType の重みを、CI の Windows の画素 (guest/d2dtextbig.golden) から読んだ値と照らす。

use proptest::prelude::*;
use sake_vector::real::Real;

use sake_vector::letters::Cover;

use super::{Mode, Order, Rendering, Shading, Tuning, Weights, sampled_level, Counts, Strength};

fn gray(value: f32, opacity: f32) -> Weights {
    Weights::of([Real::of(value); 3], Real::of(opacity), Tuning::MACHINE)
}

/// 下地が逆の色の画素の値は、重みそのもの (白は n、黒は 255 - n)。
#[test]
fn the_measured_weights() {
    let white = [(5, 9), (14, 28), (32, 61), (50, 89), (100, 151), (170, 206), (227, 238), (250, 251)];
    let black = [(5, 5), (14, 13), (32, 27), (50, 40), (100, 76), (170, 143), (227, 216), (250, 248)];
    for (value, measured) in [(1.0, white), (0.0, black)] {
        let weights = gray(value, 1.0);
        for (a, n) in measured {
            assert_eq!(weights.weigh([a; 3], Order::Rgb), [n; 3], "{value} {a}");
        }
    }
}

/// 混ぜる色は、ちょうど半分を偶数へ丸める (0.9 × 255 = 229.5、0.3 × 255 = 76.5)。
#[test]
fn the_ink_rounds_ties_to_even() {
    assert_eq!(Weights::of([Real::of(0.9), Real::of(0.3), Real::of(0.1)], Real::ONE, Tuning::MACHINE).ink(), [230, 76, 26]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn nothing_lit_weighs_nothing(ink in any::<[u8; 3]>(), opacity in 0u8..=8) {
        let color = ink.map(|value| Real::from_int(i32::from(value)) / Real::of(255.0));
        let weights = Weights::of(color, Real::from_int(i32::from(opacity)) / Real::of(8.0), Tuning::MACHINE);
        prop_assert_eq!(weights.weigh([0; 3], Order::Rgb), [0; 3]);
    }

    #[test]
    fn a_full_level_of_an_opaque_ink_weighs_full(ink in any::<[u8; 3]>()) {
        let color = ink.map(|value| Real::from_int(i32::from(value)) / Real::of(255.0));
        prop_assert_eq!(Weights::of(color, Real::ONE, Tuning::MACHINE).weigh([255; 3], Order::Rgb), [255; 3]);
    }
}

#[test]
fn the_gamma_table_covers_every_tenth() {
    assert_eq!(Tuning::new(Real::of(1.8), Real::of(0.5)), Some(Tuning::MACHINE));
    assert!(Tuning::new(Real::of(1.0), Real::ZERO).is_some());
    assert!(Tuning::new(Real::of(2.2), Real::ZERO).is_some());
    assert!(Tuning::new(Real::of(1.85), Real::ZERO).is_none());
}

#[test]
fn gray_uses_one_weight_for_the_three_colors() {
    let weights = Weights::gray([Real::of(0.8), Real::of(0.2), Real::of(0.1)], Real::ONE);
    assert_eq!(weights.weigh([sampled_level(0); 3], Order::Rgb), [0; 3]);
    assert_eq!(weights.weigh([sampled_level(16); 3], Order::Rgb), [255; 3]);
    // guest/d2dgray.golden の赤い字の 16 標本のうち 4 個が灯る画素の重み。
    assert_eq!((sampled_level(4), weights.weigh([sampled_level(4); 3], Order::Rgb)), (64, [90; 3]));
}

#[test]
fn a_gradient_stamp_scales_the_colour_and_its_alpha() {
    // 透けを掛けた色を 256 倍した値 (赤 255、緑 0、青 128、透け 255)。
    let paint = [65280, 0, 128 * 256, 65280];
    for shading in [Shading::ClearType, Shading::Gray] {
        assert_eq!(shading.stamp([0; 3], paint), Cover { color: [0; 3], alpha: [0; 3] });
        assert_eq!(shading.stamp([255; 3], paint), Cover { color: [255, 0, 128], alpha: [255; 3] });
    }
    // 透けの無い色は何も重ねない。
    assert_eq!(Shading::ClearType.stamp([255; 3], [0; 4]), Cover { color: [0; 3], alpha: [0; 3] });
}

proptest! {
    #[test]
    fn only_a_measured_level_and_mode_render(words in any::<[u32; 5]>(), short in proptest::collection::vec(any::<u32>(), 1..5)) {
        prop_assert!(Rendering::read(&short).is_none());
        let [_, _, level, geometry, mode] = words;
        if let Some(found) = Rendering::read(&words) {
            let strength = Real::from_bits(level);
            prop_assert!(strength.larger(Real::ZERO).smaller(Real::ONE).equals(strength));
            prop_assert_eq!(found.strength.is_some(), !strength.is_zero() && !strength.equals(Real::ONE));
            prop_assert!(mode <= 5);
            let expected = if strength.is_zero() { Order::Green } else if geometry == 2 { Order::Bgr } else { Order::Rgb };
            prop_assert_eq!(found.order, expected);
            let drawn = [Mode::Default, Mode::Hinted, Mode::Hinted, Mode::Hinted, Mode::Hinted, Mode::Symmetric];
            prop_assert_eq!(usize::try_from(mode).ok().and_then(|at| drawn.get(at)), Some(&found.mode));
        }
    }

    #[test]
    fn the_measured_settings_render(geometry in 0_u32..3, mode in 0_u32..6) {
        let read = [Real::of(1.8).bits(), Real::of(0.5).bits(), Real::ONE.bits(), geometry, mode];
        let expected = if geometry == 2 { Order::Bgr } else { Order::Rgb };
        prop_assert!(Rendering::read(&read).is_some_and(|found| found.order == expected));
    }
}

proptest! {
    #[test]
    fn a_sample_count_scales_to_a_level(count in any::<u8>()) {
        let expected = u16::from(count.min(16)).strict_mul(255).strict_add(8) >> 4;
        prop_assert_eq!(u16::from(sampled_level(count)), expected);
    }

    #[test]
    fn nothing_is_covered_without_a_level_or_a_paint(levels in any::<[u8; 3]>(), paint in any::<[u32; 4]>(), gray in any::<bool>()) {
        let shading = if gray { Shading::Gray } else { Shading::ClearType };
        let none = Cover { color: [0; 3], alpha: [0; 3] };
        prop_assert_eq!(shading.stamp([0; 3], paint), none);
        prop_assert_eq!(shading.stamp(levels, [0; 4]), none);
    }

    #[test]
    fn gray_weights_are_empty_at_no_level_and_full_at_the_top(ink in [0.0..=1.0_f32, 0.0..=1.0_f32, 0.0..=1.0_f32]) {
        let weights = Weights::gray(ink.map(Real::of), Real::ONE);
        prop_assert_eq!(weights.weigh([0; 3], Order::Rgb), [0; 3]);
        prop_assert_eq!(weights.weigh([255; 3], Order::Rgb), [255; 3]);
    }
}

proptest! {
    #[test]
    fn a_level_of_zero_uses_the_green_coverage(geometry in 0..3_u32, levels in any::<[u8; 3]>()) {
        let read = [Real::of(1.8).bits(), Real::of(0.5).bits(), Real::ZERO.bits(), geometry, 0];
        let found = Rendering::read(&read).ok_or_else(|| TestCaseError::fail("refused"))?;
        let [_, green, _] = levels;
        prop_assert_eq!(found.order.apply(levels), [green; 3]);
        let [red, green, blue] = levels;
        prop_assert_eq!(Order::Rgb.apply(levels), [red, green, blue]);
        prop_assert_eq!(Order::Bgr.apply(levels), [blue, green, red]);
    }
}

proptest! {
    #[test]
    fn a_strength_mixes_each_side_with_the_middle(red in 0_u32..7, green in 0_u32..7, blue in 0_u32..7, level in 0.0..=1.0_f32) {
        let counts = Counts { red, green, blue };
        let [first, middle, last] = Strength(Real::of(level)).mix(counts);
        let plain = |count: u32| count.wrapping_mul(85).div_ceil(2);
        prop_assert_eq!(middle, plain(green));
        for (found, side) in [(first, red), (last, blue)] {
            prop_assert!((plain(side.min(green)).saturating_sub(1)..=plain(side.max(green))).contains(&found));
        }
        prop_assert_eq!(Strength(Real::ONE).mix(counts), [red, green, blue].map(plain));
        prop_assert_eq!(Strength(Real::ZERO).mix(counts), [plain(green); 3]);
    }
}
