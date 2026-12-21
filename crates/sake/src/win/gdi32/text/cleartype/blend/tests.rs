//! 色の混ぜ方の表と、測った値。

use super::{CURVED, LINEAR, mix, mixed};
use crate::win::gdi32::surface::Rgb;

#[test]
fn the_tables_are_the_rounded_powers() {
    for value in 0..=u8::MAX {
        let part = f64::from(value) / 255.0;
        let rounded = |power: f64| (255.0 * libm::pow(part, power)).round();
        assert_eq!(f64::from(LINEAR[usize::from(value)]), rounded(1.2), "{value}");
        assert_eq!(f64::from(CURVED[usize::from(value)]), rounded(1.0 / 1.2), "{value}");
    }
}

#[test]
fn the_mix_matches_the_measured_pairs() {
    // CI の Windows の、黒の上の白の濃さ 0 から 6。
    let levels: Vec<u8> = (0..=6).map(|level| mixed(255, 0, level)).collect();
    assert_eq!(levels, [0, 58, 102, 144, 182, 219, 255]);
    let (ink, under) = (Rgb { red: 0x30, green: 0x20, blue: 0x10 }, Rgb { red: 0x11, green: 0x21, blue: 0x31 });
    assert_eq!(mix(ink, under, [6, 6, 6]), ink);
    assert_eq!(mix(ink, under, [0, 0, 0]), under);
    // 濃さ 6 の色も、三色が揃わなければ表を通る。
    assert_eq!(mix(ink, under, [6, 6, 0]).red, CURVED[usize::from(LINEAR[0x30])]);
}
