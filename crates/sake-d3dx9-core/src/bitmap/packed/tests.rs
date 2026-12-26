use proptest::collection::vec;
use proptest::prelude::*;

use super::unpack;

proptest! {
    #![proptest_config(crate::samples::config())]

    /// 詰めた索引は、同じ深さで解くと元に戻る。
    #[test]
    fn unpacked_indices_pack_back(indices in vec(any::<u8>(), 0..40), depth in prop::sample::select(vec![1u8, 2, 4, 8])) {
        let per = usize::from(8u8.div_euclid(depth));
        let mask = u8::try_from(1u16.wrapping_shl(u32::from(depth)).wrapping_sub(1)).unwrap_or(0);
        let small: Vec<u8> = indices.iter().map(|index| index & mask).collect();
        let row: Vec<u8> = small
            .chunks(per)
            .map(|chunk| (0..per).fold(0u8, |byte, place| byte.unbounded_shl(u32::from(depth)) | chunk.get(place).copied().unwrap_or(0)))
            .collect();
        prop_assert_eq!(unpack(&row, depth, small.len()), Some(small));
        prop_assert_eq!(unpack(&row, 3, 0), None);
    }
}
