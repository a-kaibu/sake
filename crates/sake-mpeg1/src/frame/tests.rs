use proptest::prelude::*;

use super::{Frame, Plane, Size, colored, scaled};

/// Y・Cb・Cr から B・G・R・0。
fn color(y: u8, blue: u8, red: u8) -> [u8; 4] {
    let mut out = [[1; 4]];
    colored(&[y], &[blue], &[red], &mut out);
    let [pixel] = out;
    pixel
}

/// 三つの成分を 10 ビットずつ一つの語に詰めて足す、Windows の復号器の式そのままの色。
fn packed(y: u8, blue: u8, red: u8) -> [u8; 4] {
    let part = |value: u8, zero: i32, scale: i32| (i32::from(value).wrapping_sub(zero).wrapping_mul(scale) >> 8) & 0x3ff;
    let pack = |red: i32, green: i32, blue: i32| red | green << 10 | blue << 20;
    let light = part(y, 16, 298);
    let sum = pack(light, light, light).wrapping_add(pack(0, part(blue, 128, -100), part(blue, 128, 516))).wrapping_add(pack(part(red, 128, 409), part(red, 128, -209), 0));
    let field = |left: u32| (sum.wrapping_shl(left) >> 22).clamp(0, 255);
    (field(2) | field(12) << 8 | field(22) << 16).to_le_bytes()
}

/// 16 ビットの中の掛け算は、使う五つの係数で、どの値でも広い整数で掛けて切り捨てたものと同じ。
#[test]
fn scaling_in_sixteen_bits_is_exact() {
    for (zero, whole, part) in [(16_i16, 1_i16, 42_i16), (128, 1, 153), (128, 2, 4), (128, 0, -100), (128, 0, -209)] {
        for value in 0..=255_u8 {
            let product = i32::from(i16::from(value) - zero) * i32::from(part);
            assert!(i16::try_from(product).is_ok(), "({value} - {zero}) × {part}");
            let exact = (i32::from(i16::from(value) - zero) * (i32::from(whole) * 256 + i32::from(part))) >> 8;
            assert_eq!(i32::from(scaled(value, zero, whole, part)), exact, "({value} - {zero}) × ({whole} + {part} / 256)");
        }
    }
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
                assert_eq!(color(y, blue, red), packed(y, blue, red), "({y}, {blue}, {red})");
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

proptest! {
    /// どの列から始めてどの長さに切った行も、絵の全体を一画素ずつ定義どおりに計算したものの同じ所で、絵の外は書かない。
    #[test]
    fn rows_are_cut_from_the_whole_picture(width in 1u32..70, height in 1u32..20, seed in any::<u32>(), row in 0usize..22, left in 0usize..75, len in 0usize..80) {
        let size = Size::of(width, height).unwrap();
        let mut state = seed | 1;
        let mut noisy = |plane: &mut Plane| plane.pixels.iter_mut().for_each(|pixel| {
            state = state.wrapping_mul(0x0019_660D).wrapping_add(0x3C6E_F35F);
            [*pixel, ..] = (state >> 16).to_le_bytes();
        });
        let mut frame = Frame::blank(size);
        noisy(&mut frame.y);
        noisy(&mut frame.blue);
        noisy(&mut frame.red);
        let (width, height) = (usize::from(size.width()), usize::from(size.height()));
        let pixel = |x: usize, y: usize| {
            let part = |plane: &Plane, x: usize, y: usize| plane.row(x, y).unwrap()[0];
            packed(part(&frame.y, x, y), part(&frame.blue, x / 2, y / 2), part(&frame.red, x / 2, y / 2))
        };
        // YUY2 は二画素ごとに Y・Cb・Y・Cr。奇数の幅では、大きなブロックの中の隣の列まで書く。
        let part = |plane: &Plane, x: usize, y: usize| plane.row(x, y).unwrap()[0];
        let pairs = (0..height).flat_map(|y| (0..width).step_by(2).map(move |x| (x, y)));
        let expected: Vec<u8> = pairs.flat_map(|(x, y)| [part(&frame.y, x, y), part(&frame.blue, x / 2, y / 2), part(&frame.y, x | 1, y), part(&frame.red, x / 2, y / 2)]).collect();
        prop_assert_eq!(frame.yuy2(), expected);
        let expected: Vec<u8> = (left..).take(len).flat_map(|x| if x < width && row < height { pixel(x, row) } else { [0xA5; 4] }).collect();
        let mut out = vec![0xA5; expected.len()];
        frame.bgrx_row(super::Start { row, left }, &mut out);
        prop_assert_eq!(out, expected);
        let mut whole = vec![1; 3];
        frame.bgrx(&mut whole);
        let expected: Vec<u8> = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).flat_map(|(x, y)| pixel(x, y)).collect();
        prop_assert_eq!(whole, expected);
    }
}
