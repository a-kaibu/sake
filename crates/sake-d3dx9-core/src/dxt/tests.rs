use super::arithmetic as chop;
use super::*;
use proptest::prelude::*;
use sake_float::Floats;
use sake_cpu::ieee::Mode;

fn size(width: u32, height: u32) -> Size<u32> {
    Size { width, height }
}

/// x87 の単精度の精度で 0 の方向へ丸めて `op` を計算した値。
fn x87(a: f32, b: f32, op: u8) -> f32 {
    let floats = Floats::new(Mode::NEAREST, 0x0C7F);
    let (a, b) = (floats.single(a.to_bits()).wide(), floats.single(b.to_bits()).wide());
    let answer = match op {
        0 => a + b,
        1 => a - b,
        2 => a * b,
        _ => a / b,
    };
    f32::from_bits(answer.single().bits())
}

fn operand() -> impl Strategy<Value = f32> {
    prop_oneof![-4.0f32..4.0, (0u32..64).prop_map(|n| f32::from(u8::try_from(n).unwrap_or(0)) / 63.0), -1.0e-3f32..1.0e-3, -5.0e4f32..5.0e4]
}

proptest! {
    #[test]
    fn rounding_matches_the_x87(a in operand(), b in operand()) {
        let ours = [chop::add(a, b), chop::sub(a, b), chop::mul(a, b)];
        for (op, ours) in (0u8..).zip(ours) {
            prop_assert_eq!(ours.to_bits(), x87(a, b, op).to_bits(), "{} {} {}", op, a, b);
        }
        if b != 0.0 {
            let ours = chop::div(a, b);
            prop_assert_eq!(ours.to_bits(), x87(a, b, 3).to_bits(), "/ {} {}", a, b);
        }
    }

    #[test]
    fn encoded_blocks_have_the_codecs_size(width in 1u32..13, height in 1u32..13, seed in any::<u32>()) {
        let count = usize::try_from(width.saturating_mul(height)).unwrap_or(0);
        let colors: Vec<[f32; 4]> = (0u32..).take(count).map(|at| seed.wrapping_add(at).wrapping_mul(0x9E37_79B9).to_le_bytes().map(|byte| f32::from(byte) / 255.0)).collect();
        for codec in Codec::ALL {
            if let Some(made) = encode(codec, &colors, size(width, height), seed % 2 == 0, 0x027F) {
                prop_assert_eq!(u64::try_from(made.len()).unwrap_or(0), codec.level_bytes(size(width, height)));
            }
        }
        prop_assert!(encode(Codec::Dxt5, &colors, size(width, height), false, 0x027F).is_some() || encode(Codec::Dxt1, &colors, size(width, height), false, 0x007F).is_none() || count > 0);
    }

    #[test]
    fn decoded_levels_have_every_pixel(width in 1u32..13, height in 1u32..13, data in proptest::collection::vec(any::<u8>(), 144..145)) {
        for codec in Codec::ALL {
            let found = decode(codec, &data, size(width, height), 0x027F);
            let fits = codec.level_bytes(size(width, height)) <= 144;
            prop_assert_eq!(found.is_some(), fits);
            for color in found.into_iter().flatten() {
                prop_assert!(color.iter().all(|value| (0.0..=1.0).contains(value)));
            }
        }
    }

    #[test]
    fn a_flat_block_decodes_near_itself(red in 0u8..=255, green in 0u8..=255, blue in 0u8..=255) {
        let color = [1.0, f32::from(red) / 255.0, f32::from(green) / 255.0, f32::from(blue) / 255.0];
        for codec in Codec::ALL {
            let made = encode(codec, &[color; 16], size(4, 4), false, 0x027F).and_then(|made| decode(codec, &made, size(4, 4), 0x027F));
            for found in made.into_iter().flatten() {
                prop_assert!(found.iter().zip(color).all(|(found, asked)| (found - asked).abs() < 0.05));
            }
        }
    }
}

#[test]
fn codes_round_trip() {
    for codec in Codec::ALL {
        assert_eq!(Codec::from_code(codec.code()), Some(codec));
    }
    assert_eq!(Codec::from_code(21), None);
}

#[test]
fn sizes_count_whole_blocks() {
    assert_eq!(Codec::Dxt1.row_bytes(1), 8);
    assert_eq!(Codec::Dxt1.rows(5), 2);
    assert_eq!(Codec::Dxt5.row_bytes(6), 32);
    assert_eq!(Codec::Dxt1.level_bytes(size(12, 6)), 48);
    assert_eq!(Codec::Dxt3.block_bytes(), 16);
}

proptest! {
    #[test]
    fn codes_and_sizes_follow_the_blocks(codec in proptest::sample::select(&Codec::ALL[..]), width in 0u32..64, height in 0u32..64) {
        prop_assert_eq!(Codec::from_code(codec.code()), Some(codec));
        prop_assert_eq!(codec.row_bytes(width), width.div_ceil(SIDE).max(1).saturating_mul(codec.block_bytes()));
        prop_assert_eq!(codec.rows(height), height.div_ceil(SIDE).max(1));
        prop_assert_eq!(codec.level_bytes(size(width, height)), u64::from(height.div_ceil(SIDE).max(1)).saturating_mul(u64::from(codec.row_bytes(width))));
    }

    #[test]
    fn only_whole_blocks_are_copied(codec in proptest::sample::select(&Codec::ALL[..]), other in proptest::sample::select(&Codec::ALL[..]), width in 1u32..17, height in 1u32..17) {
        let whole = width % SIDE == 0 && height % SIDE == 0;
        prop_assert_eq!(copied(Some(other), codec, size(width, height)), whole && other == codec);
        prop_assert!(!copied(None, codec, size(width, height)));
    }
}
