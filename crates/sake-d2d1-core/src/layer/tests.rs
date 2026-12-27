use proptest::prelude::*;
use sake_vector::image::Area;
use sake_vector::real::Real;

use super::{Parameters, Unmeasured, WORDS, grown, opacity};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]
    #[test]
    fn the_words_are_the_fields_in_order(words in prop::array::uniform15(any::<u32>())) {
        let read = Parameters::read(words);
        let [left, top, right, bottom, mask, antialias, a, b, c, d, x, y, strength, brush, options] = words;
        prop_assert_eq!(read.bounds, [left, top, right, bottom].map(Real::from_bits));
        prop_assert_eq!(read.place, [a, b, c, d, x, y].map(Real::from_bits));
        prop_assert_eq!((read.mask, read.antialias, read.opacity, read.brush, read.options), (mask, antialias, Real::from_bits(strength), brush, options));
    }

    #[test]
    fn bounds_are_sorted_or_open(left in -100.0f32..100.0, right in -100.0f32..100.0, mask in 0u32..2) {
        let mut words = [0; 15];
        words[0] = left.to_bits();
        words[2] = right.to_bits();
        words[4] = mask;
        let finite = Parameters::read(words).content();
        prop_assert_eq!(finite, Ok(Some([left.min(right), 0.0, left.max(right), 0.0].map(Real::of))));
        words[1] = (-f32::MAX).to_bits();
        words[3] = f32::MAX.to_bits();
        let one = Parameters::read(words).content();
        prop_assert_eq!(one, if mask == 0 { Err(Unmeasured) } else { Ok(None) });
        words[0] = f32::INFINITY.to_bits();
        words[2] = f32::NEG_INFINITY.to_bits();
        prop_assert_eq!(Parameters::read(words).content(), Ok(None));
        words[2] = 1.0f32.to_bits();
        words[1] = 0;
        words[3] = 0;
        prop_assert_eq!(Parameters::read(words).content(), Err(Unmeasured));
    }

    #[test]
    fn opacity_stays_in_a_byte(layer in any::<u32>(), alpha in any::<u32>(), strength in any::<u32>()) {
        let alone = opacity(Real::from_bits(layer), None);
        let with = opacity(Real::from_bits(layer), Some([Real::from_bits(alpha), Real::from_bits(strength)]));
        prop_assert!(with <= alone);
    }
}

proptest! {
    /// 版と滑らかさは 0 と 1 だけがある。
    #[test]
    fn only_the_two_modes_are_known(mut words in any::<[u32; WORDS]>(), antialias in 0u32..4, options in 0u32..4) {
        words[5] = antialias;
        words[14] = options;
        prop_assert_eq!(Parameters::read(words).known(), antialias < 2 && options < 2);
    }
}

proptest! {
    /// 使った範囲は大きさに入り、入っている大きさは変わらず、二度目の同じ範囲でも変わらない。
    #[test]
    fn a_layer_is_remade_when_it_is_too_small(old in 0i32..64, left in 0u32..64, top in 0u32..64, width in 0u32..64, height in 0u32..64) {
        let area = Area { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        let before = [Real::from_int(old); 2];
        let after = grown(before, area);
        prop_assert!(grown(after, area) == after);
        let empty = width == 0 || height == 0;
        prop_assert!(!empty || after == before);
        if !empty {
            for (side, length) in after.into_iter().zip([width, height]) {
                prop_assert!(Real::from_int(length.cast_signed()).at_most(side));
            }
        }
    }
}
