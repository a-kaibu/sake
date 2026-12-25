//! ゲストのアドレスと長さの計算 (`guest`) を、64 ビットの整数で計算した値と比べる。回る足し算は 2^32 で
//! 割った余り、確かめる足し算は 2^32 を越えなければ同じ値、切り上げと切り下げは倍数のうち一番近いもの、
//! kome のアドレスとは行って戻れる。

#[cfg(test)]
mod guest {
    use kome::GuestAddr;
    use proptest::prelude::*;
    use sake::guest::{GRANULE, PAGE, PageLen, Va, align_down, align_up, host_len, le_bytes, len32, len64};

    proptest! {
        #[test]
        fn addresses_follow_wide_arithmetic(value in any::<u32>(), by in any::<u32>()) {
            let va = Va::new(value);
            prop_assert_eq!(va.get(), value);
            let wide = u64::from(value).wrapping_add(u64::from(by));
            prop_assert_eq!(u64::from(va.wrapping_add(by).get()), wide & 0xFFFF_FFFF);
            prop_assert_eq!(va.checked_add(by).map(Va::get), u32::try_from(wide).ok());
            prop_assert_eq!(va.kome().get(), u64::from(value));
            prop_assert_eq!(Va::from_kome(va.kome()), Some(va));
            prop_assert_eq!(Va::from_kome(GuestAddr::new(u64::from(value) | (1 << 32))), None);
        }

        #[test]
        fn ranges_start_at_the_address(value in any::<u32>(), len in 0u64..(1 << 33)) {
            let range = Va::new(value).range(len);
            prop_assert_eq!(range.is_some(), len != 0);
            if let Some(range) = range {
                prop_assert_eq!(range.start().get(), u64::from(value));
                prop_assert_eq!(range.byte_len(), Some(len));
            }
        }

        #[test]
        fn alignment_picks_the_nearest_multiple(value in any::<u32>(), shift in 0u32..32) {
            let align = 1u32 << shift;
            let wide = u64::from(value).div_ceil(u64::from(align)).checked_mul(u64::from(align));
            prop_assert_eq!(align_up(value, align), wide.and_then(|wide| u32::try_from(wide).ok()));
            let down = align_down(value, align);
            prop_assert_eq!(down & align.wrapping_sub(1), 0);
            prop_assert!(down <= value && value.wrapping_sub(down) < align);
        }

        #[test]
        fn page_lengths_are_whole_pages(bytes in any::<u32>()) {
            for (len, unit) in [(PageLen::covering(bytes), PAGE), (PageLen::granules(bytes), GRANULE)] {
                prop_assert_eq!(len.map(PageLen::get), align_up(bytes.max(1), unit));
                prop_assert!(len.is_none_or(|len| len.get() != 0 && len.get().is_multiple_of(PAGE)));
            }
        }

        #[test]
        fn lengths_convert_without_loss(len in any::<u32>(), big in any::<usize>()) {
            prop_assert_eq!(host_len(len), usize::try_from(len).unwrap_or(usize::MAX));
            prop_assert_eq!(len32(host_len(len)), Some(len));
            prop_assert_eq!(len64(big), u64::try_from(big).unwrap_or(u64::MAX));
            prop_assert_eq!(len32(big), u32::try_from(big).ok());
        }

        #[test]
        fn little_endian_lists_join_their_bytes(units in proptest::collection::vec(any::<u16>(), 0..8), words in proptest::collection::vec(any::<u32>(), 0..8)) {
            let wide = le_bytes(&units);
            let (pairs, rest) = wide.as_chunks::<2>();
            prop_assert!(rest.is_empty());
            prop_assert_eq!(pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect::<Vec<_>>(), units);
            let bytes = le_bytes(&words);
            let (quads, rest) = bytes.as_chunks::<4>();
            prop_assert!(rest.is_empty());
            prop_assert_eq!(quads.iter().map(|quad| u32::from_le_bytes(*quad)).collect::<Vec<_>>(), words);
        }
    }
}
