use super::{NEUTRAL, Size, by_value, chroma, clamped, light, value_of};

/// Y・Cb・Cr から B・G・R・0。
fn color(y: u8, blue: u8, red: u8) -> [u8; 4] {
    clamped(light(y).wrapping_add(chroma(blue, red)))
}

#[test]
fn sizes_round_up_to_macroblocks() {
    let read = |width, height| Size::of(width, height).map(|size| (size.width(), size.height(), size.columns(), size.macroblocks()));
    assert_eq!(read(160, 120), Some((160, 120, 10, 80)));
    assert_eq!(read(1, 17), Some((1, 17, 1, 2)));
    assert_eq!(read(4095, 4095), Some((4095, 4095, 256, 65_536)));
    assert_eq!((read(0, 1), read(1, 0), read(4096, 1), read(1, 4096)), (None, None, None, None));
}

/// 三つの成分の和を 10 ビットずつの桁に持つので、下の成分の桁上がりが 0〜2 入り、512 以上の和は負に見えて 0 になる。
#[test]
fn colors_carry_between_the_packed_fields() {
    let clamp = |value: i32| ((value + 512).rem_euclid(1024) - 512).clamp(0, 255);
    let (mut carried, mut wrapped) = (0, 0);
    for y in 0..=255_u8 {
        for blue in (0..=255_u8).step_by(5) {
            for red in (0..=255_u8).step_by(5) {
                let part = |value: u8, zero: i32, scale: i32| ((i32::from(value) - zero) * scale) >> 8;
                let light = part(y, 16, 298);
                let [b, g, r, zero] = color(y, blue, red).map(i32::from);
                assert_eq!((r, zero), (clamp(light + part(red, 128, 409)), 0));
                for (value, plain) in [(b, light + part(blue, 128, 516)), (g, light + part(blue, 128, -100) + part(red, 128, -209))] {
                    assert!((0..=2).any(|carry| value == clamp(plain + carry)), "({y}, {blue}, {red}): {value} と {plain}");
                    carried += i32::from(value != clamp(plain));
                    wrapped += i32::from(plain > 511 && value == 0);
                }
            }
        }
    }
    assert!(carried > 0 && wrapped > 0);
    assert_eq!((color(16, 128, 128), color(235, 128, 128)), ([0; 4], [254, 254, 254, 0]));
}

/// 色差の分は Cb だけの分と Cr だけの分の和に分かれ (色の無い値の分は 0)、表はその分をバイトの値ごとに持つ。
#[test]
fn the_tables_give_the_same_pixels() {
    assert_eq!(chroma(NEUTRAL, NEUTRAL), 0);
    let (lights, blues, reds) = (by_value(light), by_value(|blue| chroma(blue, NEUTRAL)), by_value(|red| chroma(NEUTRAL, red)));
    for blue in 0..=255_u8 {
        assert_eq!(value_of(&lights, blue), light(blue));
        for red in 0..=255_u8 {
            assert_eq!(value_of(&blues, blue).wrapping_add(value_of(&reds, red)), chroma(blue, red), "({blue}, {red})");
        }
    }
}
