//! 使い道の表と標本の数の性質。

use super::{NoLevels, Samples, entry, quality, samples, support};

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
