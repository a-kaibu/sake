//! 音量の試験。

use super::{FULL, Master, accepted, apply};

proptest::proptest! {
    #[test]
    fn only_levels_between_zero_and_one_are_taken(bits in proptest::prelude::any::<u32>()) {
        let value = f32::from_bits(bits);
        proptest::prop_assert_eq!(accepted(bits), (0.0..=1.0).contains(&value));
    }

    #[test]
    fn the_gain_scales_each_channel(left in proptest::prelude::any::<i16>(), right in proptest::prelude::any::<i16>(), muted in 0_u32..3) {
        let mut bytes: Vec<u8> = [left, right].into_iter().flat_map(i16::to_le_bytes).collect();
        let half = 0.5_f32.to_bits();
        let master = Master { level: FULL, muted };
        proptest::prop_assert_eq!(master.factor(half), if muted == 0 { 0.5 } else { 0.0 });
        apply(&mut bytes, master, &[FULL, half]);
        let halved = (f32::from(right) * 0.5).round();
        let (first, second) = if muted == 0 { (f32::from(left), halved) } else { (0.0, 0.0) };
        let out: Vec<f32> = bytes.as_chunks::<2>().0.iter().map(|pair| f32::from(i16::from_le_bytes(*pair))).collect();
        proptest::prop_assert_eq!(out, vec![first, second]);
    }
}
