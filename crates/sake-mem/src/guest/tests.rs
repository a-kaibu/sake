//! 番地と長さの計算の性質。揃えた値は 64 ビットの倍数の数え方と、重なりは小さな範囲のバイトの集まりと比べる。

use proptest::prelude::{ProptestConfig, Strategy, any, prop, prop_assert, prop_assert_eq, prop_oneof, proptest};

use super::{Extent, GRANULE, Item, PAGE, PageLen, Ptr, To, Va, align_down, align_up, le_bytes, overlaps};

/// 端と、倍数の隣の混ざる値。
fn value() -> impl Strategy<Value = u32> {
    prop_oneof![any::<u32>(), 0..5u32, 0xFFFF_FFFA..=u32::MAX, (0..0xFFFFu32, 0..3u32).prop_map(|(high, low)| (high << 16).wrapping_add(low).wrapping_sub(1))]
}

/// `value` 以上で一番小さい `align` の倍数 (64 ビットで)。
fn above(value: u32, align: u32) -> u64 {
    u64::from(value).div_ceil(u64::from(align)).saturating_mul(u64::from(align))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 揃えた値は、上と下の一番近い倍数。32 ビットに収まらなければ無し。
    #[test]
    fn alignment_picks_the_nearest_multiple(value in value(), power in 0..32u32) {
        let align = 1 << power;
        prop_assert_eq!(align_up(value, To(align)).map(u64::from), Some(above(value, align)).filter(|up| u32::try_from(*up).is_ok()));
        let down = u64::from(align_down(value, To(align)));
        prop_assert!(down.is_multiple_of(align.into()) && down <= value.into() && u64::from(value) < down.saturating_add(align.into()));
    }

    /// ページの長さは、`bytes` を覆う一番短い、0 でない倍数。
    #[test]
    fn page_lengths_are_whole_pages(bytes in value()) {
        for (len, unit) in [(PageLen::covering(bytes), PAGE), (PageLen::granules(bytes), GRANULE)] {
            prop_assert_eq!(len.map(|len| u64::from(len.get())), Some(above(bytes.max(1), unit)).filter(|up| u32::try_from(*up).is_ok()));
        }
    }

    /// 重なりは、同じ番地のバイトが両方にあること。
    #[test]
    fn extents_overlap_where_they_share_a_byte(a in 0..12u32, a_len in 0..6usize, b in 0..12u32, b_len in 0..6usize, base in prop_oneof![any::<u32>(), 0..1u32]) {
        let bytes = |at: u32, len: usize| (0..len).map(move |step| usize::try_from(at).unwrap().saturating_add(step));
        let shared = bytes(a, a_len).any(|at| bytes(b, b_len).any(|other| at == other));
        let base = base.min(0xFFFF_FF00);
        prop_assert_eq!(overlaps(Extent { at: base.saturating_add(a), len: a_len }, Extent { at: base.saturating_add(b), len: b_len }), shared);
    }

    /// 並べたバイトを切り分けて読むと、元の値に戻る。
    #[test]
    fn little_endian_bytes_read_back(words in prop::collection::vec(any::<u32>(), 0..9), halves in prop::collection::vec(any::<u16>(), 0..9)) {
        let bytes = le_bytes(&words);
        prop_assert!(bytes.as_chunks::<4>().1.is_empty());
        prop_assert_eq!(bytes.as_chunks::<4>().0.iter().map(|four| u32::from_le_bytes(*four)).collect::<Vec<_>>(), words);
        let bytes = le_bytes(&halves);
        prop_assert_eq!(bytes.as_chunks::<2>().0.iter().map(|two| u16::from_le_bytes(*two)).collect::<Vec<_>>(), halves);
    }
}

proptest! {
    #[test]
    fn a_pointer_is_near_exactly_below_four_gib(value in prop_oneof![any::<u64>(), 0u64..0x20, 0xFFFF_FFF0u64..0x1_0000_0010]) {
        let near = Ptr::new(value).near();
        prop_assert_eq!(near.map(|va| u64::from(va.get())), (value <= 0xFFFF_FFFF).then_some(value));
    }
}

proptest! {
    /// 並ぶ要素は、初めの番地から大きさずつ離れる (2^32 で回る)。
    #[test]
    fn items_lie_one_after_another(base in any::<u32>(), index in any::<u32>(), size in 0u32..0x1_0000) {
        let here = Va::new(base).item(Item { index, size });
        prop_assert_eq!(Va::new(base).item(Item { index: 0, size }), Va::new(base));
        prop_assert_eq!(Va::new(base).item(Item { index: index.wrapping_add(1), size }), here.wrapping_add(size));
    }
}
