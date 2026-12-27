//! 使い道の表と標本の数の性質。

use crate::formats::Sampled;
use super::{NoLevels, Samples, entry, flagged_quality, quality, samples, support};

/// 塗る先に多くの標本を持てる旗 (D3D11_FORMAT_SUPPORT_MULTISAMPLE_RENDERTARGET)。
const MANY_TARGET: u32 = 0x20_0000;

/// 表の中は表の値、外は使い道も標本も無い。形が無ければ使い道も無い。
#[test]
fn the_table_ends_where_the_names_end() {
    for format in (0..300).chain([u32::MAX]) {
        assert_eq!(entry(format).is_some(), format < 0x86, "{format}");
        assert_eq!(entry(format).unwrap_or((0, Samples::Unknown)), (support(format), samples(format)), "{format}");
        assert!(samples(format) != Samples::Unknown || support(format) == 0, "{format}");
    }
}

/// 多くの標本の塗る先になる形は 16 まで答え、1 つだけの形は多くの標本の塗る先にならない。
#[test]
fn a_multisampled_target_takes_sixteen_samples() {
    for format in 0..0x86 {
        let many = support(format) & MANY_TARGET != 0;
        assert!(!many || quality(samples(format), 16) == Ok(1), "{format}");
    }
}

/// 段を答える数は、形ごとに 1 から 32。受ける数は 2 の冪だけ。
#[test]
fn counts_are_answered_from_one_to_thirty_two() {
    for count in (0..70).chain([u32::MAX]) {
        assert_eq!(quality(Samples::Unknown, count), Err(NoLevels::Format));
        let refused = count == 0 || count > 32;
        for (samples, most) in [(Samples::One, 1), (Samples::All, 16)] {
            let answer = if refused { Err(NoLevels::Count) } else { Ok(u32::from(count.is_power_of_two() && count <= most)) };
            assert_eq!(quality(samples, count), answer, "{count}");
        }
    }
}

/// 版 1 の問いは、旗が 0 なら版 0 と同じで、旗があれば段を減らすだけ (断る訳は同じ)。測っていない旗は答えない。
#[test]
fn flags_only_take_levels_away() {
    for format in 0..0x86 {
        for count in 0..40 {
            let plain = quality(samples(format), count);
            assert_eq!(flagged_quality(Sampled { format, count, flags: 0 }), Some(plain), "{format} {count}");
            for flags in 1..4 {
                let kept = flagged_quality(Sampled { format, count, flags }).expect("測った旗");
                assert_eq!(kept.err(), plain.err(), "{format} {count} {flags}");
                assert!(kept.unwrap_or(0) <= plain.unwrap_or(0), "{format} {count} {flags}");
                assert!(matches!(count, 1 | 4) || kept.unwrap_or(0) == 0, "{format} {count} {flags}");
            }
            assert_eq!(flagged_quality(Sampled { format, count, flags: 4 }), None);
        }
    }
}

proptest::proptest! {
    #[test]
    fn flagged_levels_never_exceed_the_plain_ones(format in 0u32..0x86, count in 0u32..40, flags in 0u32..8) {
        let plain = quality(samples(format), count);
        match flagged_quality(Sampled { format, count, flags }) {
            None => proptest::prop_assert!(flags > 3),
            Some(Ok(levels)) => proptest::prop_assert!(levels == 0 || Ok(levels) == plain),
            Some(Err(refused)) => proptest::prop_assert_eq!(Err(refused), plain),
        }
    }
}
