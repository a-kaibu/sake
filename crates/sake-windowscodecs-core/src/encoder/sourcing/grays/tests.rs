use proptest::prelude::*;
use sake_image::Depth;

use super::{Grays, Numbering, found};

/// 左の画素を上の桁にして、`bits` ビットの値を `per` 個ずつ一バイトに詰める。
fn packed(values: &[u8], (bits, per): (u32, usize)) -> Vec<u8> {
    values.chunks(per).map(|byte| byte.iter().copied().chain(std::iter::repeat(0)).take(per).fold(0u8, |packed, value| packed.rotate_left(bits) | value)).collect()
}

/// 深さと、そのビット数、一バイトの画素の数、値の間の濃さ。
fn depths() -> impl Strategy<Value = (Depth, (u32, usize), u32)> {
    prop_oneof![Just((Depth::One, (1, 8), 255)), Just((Depth::Two, (2, 4), 85)), Just((Depth::Four, (4, 2), 17)), Just((Depth::Eight, (8, 1), 1))]
}

proptest! {
    /// 番号の行を色に戻すと、元の値の濃さになる。
    #[test]
    fn a_row_is_numbered_in_order_of_appearance(((depth, shape, step), raw) in (depths(), proptest::collection::vec(any::<u8>(), 1..24))) {
        let values: Vec<u8> = raw.iter().map(|value| value.checked_shr(8u32.saturating_sub(shape.0)).unwrap_or(0)).collect();
        let width = u32::try_from(values.len()).unwrap();
        let line = packed(&values, shape);
        let seen = found(&line, depth, (width, 1));
        let mut expected = Vec::new();
        for value in &values {
            if !expected.contains(value) {
                expected.push(*value);
            }
        }
        prop_assert_eq!(&seen, &expected);
        let numbers: Vec<u8> = values.iter().map(|value| u8::try_from(expected.iter().position(|known| known == value).unwrap()).unwrap()).collect();
        let mut out = vec![0xAA; values.len()];
        Numbering { values: seen.clone(), from: depth, to: Depth::Eight }.row(width, &line, &mut out).unwrap();
        prop_assert_eq!(out, numbers);
        let levels: Vec<u32> = expected.iter().map(|&value| 0xFF00_0000 | (u32::from(value).saturating_mul(step).saturating_mul(0x0001_0101))).collect();
        prop_assert_eq!(Grays { source: 1, depth, values: seen }.colors(), levels);
    }

    /// 値の順がそのままの白黒の行は、余りのビットも源のままで、そうでなければ余りは 0。
    #[test]
    fn black_and_white_rows_keep_their_spare_bits(byte: u8, width in 1u32..8) {
        let numbered = |values: &[u8]| {
            let mut out = [0x55];
            Numbering { values: values.to_vec(), from: Depth::One, to: Depth::One }.row(width, &[byte], &mut out).map(|()| out)
        };
        let shown = u8::MAX.checked_shl(8u32.saturating_sub(width)).unwrap_or(0);
        prop_assert_eq!(numbered(&[0, 1]).ok(), Some([byte]));
        prop_assert_eq!(numbered(&[1, 0]).ok(), Some([!byte & shown]));
    }
}
