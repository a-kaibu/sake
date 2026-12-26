//! 番地と口の番号の性質。64 ビットで数えた答えと比べる。

use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};

use super::{Slots, Table, Window, stencil_reference, words};

proptest! {
    #[test]
    fn entries_are_a_stride_apart(base in any::<u32>(), stride in any::<u32>(), index in 0u32..1000) {
        let wide = u64::from(base).wrapping_add(u64::from(index).wrapping_mul(u64::from(stride)));
        prop_assert_eq!(Table { base, stride }.at(index), u32::try_from(wide).ok());
    }

    #[test]
    fn slots_stay_within_their_limit(start in any::<u32>(), count in 0u32..2000, limit in 0u32..1000, at in 0u32..2000) {
        let slots = Slots { start, count };
        let end = u64::from(start).wrapping_add(u64::from(count));
        prop_assert_eq!(slots.fits(limit), end <= u64::from(limit));
        prop_assert_eq!(u64::from(slots.nth(at)), u64::from(start).wrapping_add(u64::from(at)).min(u64::from(u32::MAX)));
        prop_assert_eq!(slots.range().start, start);
        prop_assert_eq!(slots.range().end, slots.nth(count));
        let clipped = slots.clipped(limit);
        let [kept, more] = [clipped, clipped.wrapping_add(1)].map(|count| Slots { start, count }.fits(limit));
        prop_assert!(clipped <= count && (clipped == 0 || kept));
        prop_assert!(clipped == count || !more);
        let listed = slots.wrapped();
        prop_assert_eq!(listed.len(), usize::try_from(count).expect("小さい"));
        prop_assert_eq!(listed.first().copied(), (count != 0).then_some(start));
    }

    #[test]
    fn a_window_is_inside_or_nothing(offset in 0u32..40, len in 0usize..40, size in 0usize..40) {
        let mut bytes = vec![0u8; size];
        let inside = usize::try_from(offset).expect("小さい").wrapping_add(len) <= size;
        let window = Window { offset, len };
        prop_assert_eq!(window.of(&bytes).map(<[u8]>::len), inside.then_some(len));
        prop_assert_eq!(window.of_mut(&mut bytes).map(|found| found.len()), inside.then_some(len));
    }

    #[test]
    fn pointer_counts_and_references(count in any::<u32>(), value in any::<u32>()) {
        prop_assert_eq!(words(count).map(|len| len.checked_div(4)), words(count).map(|_| usize::try_from(count).ok()));
        prop_assert_eq!(stencil_reference(value), value.wrapping_rem(256));
    }
}
