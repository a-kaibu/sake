//! ゲストのアドレスと長さの計算 (`guest`) を、64 ビットの整数で計算した値と比べる。回る足し算は 2^32 で
//! 割った余り、確かめる足し算は 2^32 を越えなければ同じ値、切り上げと切り下げは倍数のうち一番近いもの、
//! kome のアドレスとは行って戻れる。

#[cfg(test)]
mod guest {
    use kome::GuestAddr;
    use proptest::prelude::*;
    use sake::guest::{Va, align_down, align_up, host_len, len32, len32_saturating, len64};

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
        fn lengths_convert_without_loss(len in any::<u32>(), big in any::<usize>()) {
            prop_assert_eq!(Some(host_len(len)), usize::try_from(len).ok());
            prop_assert_eq!(len32(host_len(len)), Some(len));
            prop_assert_eq!(Some(len64(big)), u64::try_from(big).ok());
            prop_assert_eq!(len32(big), u32::try_from(big).ok());
            prop_assert_eq!(len32_saturating(big), match u32::try_from(big) { Ok(value) => value, Err(_) => u32::MAX });
        }
    }
}
