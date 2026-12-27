use proptest::prelude::*;

use super::{PAGE_GUARD, PAGE_NOCACHE, PageProtect, Protect, Protection, executed, protect};
use kome::Prot;

#[test]
fn every_protect_value_has_one_meaning() {
    let valid = [(0x01, PageProtect::NoAccess), (0x02, PageProtect::ReadOnly), (0x04, PageProtect::ReadWrite), (0x10, PageProtect::Execute), (0x20, PageProtect::ExecuteRead), (0x40, PageProtect::ExecuteReadWrite)];
    for value in 0..0x800u32 {
        let guard = value & PAGE_GUARD != 0;
        let page = valid.iter().find(|(raw, _)| *raw == value & !PAGE_GUARD).map(|(_, page)| *page);
        let expected = page.filter(|page| !guard || *page != PageProtect::NoAccess).map(|page| Protection { page, guard });
        match protect(value) {
            Protect::Valid(protection) => {
                assert_eq!(Some(protection), expected, "{value:#x}");
                assert_eq!(protection.value(), value, "{value:#x}");
                let page = if protection.page == PageProtect::Execute { PageProtect::ExecuteRead } else { protection.page };
                assert_eq!(Protection::from_prot(protection.prot()), Some(Protection { page, guard }), "{value:#x}");
                assert_eq!(PageProtect::from_prot(protection.page.prot()), Some(page), "{value:#x}");
            }
            Protect::Invalid => assert!(expected.is_none() && (value & 0x600 == 0 || guard && value & PAGE_NOCACHE != 0) && ![0x08, 0x80].contains(&(value & !PAGE_GUARD)), "{value:#x}"),
            Protect::WriteCopy(written) => {
                let page = if value & 0x08 != 0 { PageProtect::ReadWrite } else { PageProtect::ExecuteReadWrite };
                assert!([0x08, 0x80].contains(&(value & !PAGE_GUARD)) && written == Protection { page, guard }, "{value:#x}");
            }
            Protect::PageCache => assert!(expected.is_none() && !(guard && value & PAGE_NOCACHE != 0), "{value:#x}"),
        }
    }
    assert_eq!(Protection::plain(PageProtect::ReadWrite).value(), 0x04);
    assert_eq!(Protection::from_prot(Prot::NONE.guarded()), None);
}


proptest! {
    #[test]
    fn an_execute_only_page_keeps_its_guard(shown: u32) {
        let answer = executed(shown);
        prop_assert_eq!(answer & !PAGE_GUARD, PageProtect::Execute.value());
        prop_assert_eq!(answer & PAGE_GUARD, shown & PAGE_GUARD);
    }
}
