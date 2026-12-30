//! 正弦と余弦の試験。

use proptest::prelude::*;

use crate::shading::wave::sine_cosine;

/// Windows の描画装置で測った角と、正弦と余弦 (guest/d3d11sincos.golden から)。
const MEASURED: [(u32, [u32; 2]); 10] = [
    (0x5300_0000, [0x0000_0000, 0x3F80_0000]),
    (0x5100_0000, [0x0000_0000, 0x3F80_0000]),
    (0x3F00_0000, [0x3EF5_7741, 0x3F60_A941]),
    (0x3F49_0FDB, [0x3F35_04F3, 0x3F35_04F3]),
    (0x3F49_0FDC, [0x3F35_04F4, 0x3F35_04F2]),
    (0x3F96_CBE3, [0x3F6C_8348, 0x3EC3_EF5E]),
    (0x41A3_5CE2, [0x3F80_0000, 0xB33B_BD2E]),
    (0x3FFB_5C48, [0x3F6C_7CE3, 0xBEC4_0E5C]),
    (0x9326_2917, [0x0000_0000, 0x3F80_0000]),
    (0xC476_545F, [0x3F68_CEE6, 0x3ED4_F1CA]),
];

#[test]
fn angles_match_the_measured_words() {
    for (angle, made) in MEASURED {
        assert_eq!(sine_cosine(angle), made, "{angle:08x}");
    }
}

#[test]
fn angles_at_the_edges() {
    let one = 1.0f32.to_bits();
    assert_eq!(sine_cosine(0), [0, one]);
    assert_eq!(sine_cosine(0x8000_0000), [0x8000_0000, one]);
    assert_eq!(sine_cosine(1), [0, one]);
    assert_eq!(sine_cosine(f32::INFINITY.to_bits()), [0xFFC0_0000; 2]);
    assert_eq!(sine_cosine(f32::NEG_INFINITY.to_bits()), [0xFFC0_0000; 2]);
    assert_eq!(sine_cosine(0xFF83_42BB), [0xFFC3_42BB; 2]);
}

proptest! {
    #[test]
    fn finite_angles_stay_on_the_circle(angle in -1000.0f32..1000.0) {
        let [sine, cosine] = sine_cosine(angle.to_bits()).map(f32::from_bits);
        let square = f64::from(sine) * f64::from(sine) + f64::from(cosine) * f64::from(cosine);
        prop_assert!((square - 1.0).abs() < 1e-4);
    }
}
