use sake_geom::Span;
use proptest::prelude::*;

use super::{PAGE, Pages};

/// ページの境の周りと、空間の両端の番地。
fn number() -> impl Strategy<Value = u32> {
    prop_oneof![any::<u32>(), 0u32..0x1_0000, (0u32..0x1_0000).prop_map(|below| u32::MAX.saturating_sub(below))]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn covering_touches_exactly_the_asked_pages(addr in number(), size in number()) {
        let page = u64::from(PAGE);
        let past = u64::from(addr).saturating_add(u64::from(size));
        let (first, last) = (u64::from(addr).div_euclid(page), past.div_ceil(page));
        let fits = u32::try_from(last.saturating_mul(page)).is_ok();
        match Pages::covering(Span { start: addr, len: size }) {
            Some(pages) => {
                prop_assert!(fits);
                prop_assert_eq!((u64::from(pages.first), u64::from(pages.end)), (first.saturating_mul(page), last.saturating_mul(page)));
                prop_assert_eq!(u64::from(pages.len()), last.saturating_sub(first).saturating_mul(page));
                prop_assert!(!pages.is_empty());
            }
            None => prop_assert!(!fits || last == first),
        }
    }

    #[test]
    fn within_is_containment(addr in number(), size in number(), base in number(), len in number()) {
        if let Some(pages) = Pages::covering(Span { start: addr, len: size }) {
            let held = u64::from(base).saturating_add(u64::from(len));
            let expected = u32::try_from(held).is_ok() && u64::from(base) <= u64::from(pages.first) && u64::from(pages.end) <= held;
            prop_assert_eq!(pages.within(Span { start: base, len }), expected);
        }
    }
}

#[test]
fn covering_at_the_ends() {
    assert_eq!(Pages::covering(Span { start: 0x1_0FFF, len: 2 }), Some(Pages { first: 0x1_0000, end: 0x1_2000 }));
    assert_eq!(Pages::covering(Span { start: 0xFFFF_F000, len: 0x1000 }), None);
    assert_eq!(Pages::covering(Span { start: 0x1000, len: 0 }), None);
    assert!(Pages { first: 0x1_0000, end: 0x1_2000 }.within(Span { start: 0x1_0000, len: 0x2000 }));
    assert!(!Pages { first: 0x1_0000, end: 0x1_3000 }.within(Span { start: 0x1_0000, len: 0x2000 }));
}
