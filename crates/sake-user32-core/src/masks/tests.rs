use super::{Advance, Change, Grown, Items, Less, Mask, Rva, Span, half, is_odd, is_ordinal, low_byte};
use proptest::prelude::*;
use sake_num::Clamped;

proptest! {
    #[test]
    fn a_mask_splits_a_value(mask: u32, value: u32) {
        let (kept, cleared) = (Mask(mask).kept(value), Mask(mask).cleared(value));
        prop_assert_eq!(kept | cleared, value);
        prop_assert_eq!(kept & cleared, 0);
        prop_assert_eq!(Mask(mask).kept(cleared), 0);
    }

    #[test]
    fn a_change_stays_within_a_mask(mask: u32, old: u32, flipped: u32) {
        let inside = Mask(mask).kept(flipped);
        let covered = Mask(mask).covers(Change { old, new: old ^ inside });
        prop_assert!(covered);
        let outside = Mask(mask).covers(Change { old, new: old ^ flipped });
        prop_assert_eq!(outside, inside == flipped);
    }

    #[test]
    fn small_parts_of_a_value(value: u32) {
        prop_assert_eq!(low_byte(value), u32::from(value.to_le_bytes()[0]));
        prop_assert_eq!(is_ordinal(value), value < 65536);
        prop_assert_eq!(Grown { base: half(value), by: half(value) }.total(), value.saturating_sub(u32::from(is_odd(value))));
    }

    #[test]
    fn amounts_saturate(a: u32, b: u32, c: i32, d: i32, advance: u16, kern: i16) {
        prop_assert_eq!(u64::from(Grown { base: a, by: b }.total()), u64::from(a).saturating_add(u64::from(b)).min(u64::from(u32::MAX)));
        prop_assert_eq!(Less { from: c, by: d }.value(), c.saturating_sub(d));
        let wide = i64::from(c).saturating_add(i64::from(advance)).saturating_add(i64::from(kern));
        let found = Advance { width: c, advance, kern }.total();
        prop_assume!(c.checked_add(100_000).is_some() && c.checked_sub(100_000).is_some());
        prop_assert_eq!(i64::from(found), wide);
    }

    #[test]
    fn an_address_wraps(base: u32, offset: u32, index in 0..100_u32) {
        prop_assert_eq!(Rva { base, offset }.address(), base.wrapping_add(offset));
        prop_assert_eq!(Items { base, size: offset }.at(index), base.wrapping_add(index.wrapping_mul(offset)));
    }

    #[test]
    fn a_span_ends_after_its_length(start: u32, len: u32) {
        prop_assert_eq!(Span { start, len }.end().map(u64::from), start.checked_add(len).map(u64::from));
        let range = Span { start, len }.range();
        prop_assert_eq!(range.len(), usize::clamped(u64::from(len)));
    }
}
