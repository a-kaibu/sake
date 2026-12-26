//! 行の置き場の受け方の性質。行を一つずつ置いて数えたものや、広い整数の計算と比べる。

use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};
use sake_image::Size;

use super::{Lines, aligned, cached, scaled, wide_enough};
use crate::refusal::Refusal;

/// 大きさ。小さな値・境の値・整数の端が混ざる。
fn length() -> impl Strategy<Value = u32> {
    prop_oneof![0..40u32, Just(0x0FFF_FFFF), Just(0x3FFF_FFFF), Just(0x7FFF_FFFF), Just(0xFFFF_FFFC), Just(u32::MAX), any::<u32>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 置き場の長さは、行を一つずつ置いた最後の行の終わり。
    #[test]
    fn a_span_ends_with_the_last_row(row in 0..40u32, stride in 0..40u32, height in 0..20u32, size in 0..900u32) {
        let end = (0..height).map(|line| u64::from(line).saturating_mul(u64::from(stride)).saturating_add(u64::from(row))).max().unwrap_or(0);
        let lines = Lines { row: u64::from(row), stride, height };
        prop_assert_eq!(lines.span(), end);
        let expected = if u64::from(size) < end { Err(Refusal::InsufficientBuffer) } else { Ok(()) };
        prop_assert_eq!(lines.long_enough(size), expected);
    }

    /// 行の幅は一行のバイト数以上だけを受ける。
    #[test]
    fn a_stride_holds_a_row(row in length(), stride in length()) {
        let expected = if stride < row { Err(Refusal::InvalidArgument) } else { Ok(()) };
        prop_assert_eq!(wide_enough(u64::from(row), stride), expected);
    }

    /// 切り上げは、`row` 以上の最小の 4 の倍数。
    #[test]
    fn a_row_is_rounded_up_to_four(row in length()) {
        let wide = u64::from(row).next_multiple_of(4);
        match aligned(u64::from(row)) {
            Ok(found) => prop_assert_eq!(u64::from(found), wide),
            Err(refused) => {
                prop_assert_eq!(refused, Refusal::ValueOverflow);
                prop_assert!(wide > u64::from(u32::MAX));
            }
        }
    }

    /// 大きさの変換の上限: 行のビット数は 31 ビット、4 の倍数の行の幅と高さの積は 32 ビット。
    #[test]
    fn a_scaled_picture_fits_in_32_bits(bits in prop_oneof![Just(1u8), Just(8), Just(24), Just(32), Just(64)], width in length(), height in length()) {
        let row = u128::from(width).saturating_mul(u128::from(bits)).saturating_add(7);
        let fits = row <= 0x7FFF_FFFF && row.div_euclid(8).next_multiple_of(4).saturating_mul(u128::from(height)) <= u128::from(u32::MAX);
        prop_assert_eq!(scaled(bits, Size { width, height }), if fits { Ok(()) } else { Err(Refusal::ValueOverflow) });
    }

    /// 上の 4 ビットを除いた option が 1 か 2 のときだけ受ける。
    #[test]
    fn only_two_cache_options_work(option in 0..5u32, upper in 0..16u32) {
        let expected = [Err(Refusal::InvalidArgument), Ok(false), Ok(true), Err(Refusal::OutOfMemory), Err(Refusal::OutOfMemory)];
        prop_assert_eq!(Some(&cached((upper << 28) | option)), expected.iter().zip(0u32..).find(|(_, at)| *at == option).map(|(answer, _)| answer));
    }
}
