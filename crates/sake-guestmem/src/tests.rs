//! 頁の番号の性質。番地と頁の対応を、番地そのものの割り算と比べる。

use proptest::prelude::{ProptestConfig, any, prop_assert, prop_assert_eq, prop_oneof, proptest};

use crate::{PAGE, Page, PageOf, WidePage};
use sake_isa::Addr64;

#[test]
fn every_page_starts_at_its_number_times_the_page() {
    for (number, start) in (0..=u32::MAX).step_by(0x1000).enumerate() {
        let page = Page::holding(start | 0xFFF);
        assert_eq!((usize::try_from(page.number()), page.start()), (Ok(number), start));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 頁は、先頭から [`PAGE`] バイトの番地だけを含み、次の頁はその続き (32 ビットで回る)。
    #[test]
    fn a_page_holds_the_addresses_from_its_start(addr in prop_oneof![any::<u32>(), 0..0x3000u32, 0xFFFF_D000..=u32::MAX]) {
        let page = Page::of(addr);
        prop_assert_eq!(page.start(), addr.wrapping_sub(addr.wrapping_rem(PAGE)));
        prop_assert_eq!(Page::numbered(page.number()), Some(page));
        prop_assert_eq!(page.next().start(), page.start().wrapping_add(PAGE));
    }

    /// 64 ビットの番地の頁も同じ。
    #[test]
    fn wide_pages_hold_their_addresses(addr in prop_oneof![any::<u64>(), 0..0x3000u64, 0xFFFF_FFFF_FFFF_C000..=u64::MAX]) {
        let page = WidePage::holding(Addr64::new(addr));
        let start = page.start().get();
        prop_assert!(start.is_multiple_of(u64::from(PAGE)) && addr.wrapping_sub(start) < u64::from(PAGE));
        prop_assert_eq!(page.after().start().get(), start.wrapping_add(u64::from(PAGE)));
        prop_assert_eq!(page.after(), WidePage::holding(Addr64::new(start.wrapping_add(u64::from(PAGE)))));
    }
}
