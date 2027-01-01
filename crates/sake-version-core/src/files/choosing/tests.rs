//! 版の情報を選ぶ性質。

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::resources::Screen;
use sake_ordered::BTreeMap;
use sake_pe::{Data, Key, Resources};

use super::{Chosen, choose, screen_of};

proptest! {
    #[test]
    fn prop_the_chosen_data_is_a_version_of_the_resources(
        entries in prop::collection::vec((15_u16..18, 0_u16..3, prop_oneof![Just(0_u16), Just(9), Just(0x409), Just(0x411), Just(0x407)]), 0..6),
        screen in prop_oneof![Just(0x409_u16), Just(0x411)],
    ) {
        let mut table: BTreeMap<(Key, Key), Vec<Data>> = BTreeMap::new();
        for (at, (kind, name, language)) in (0_u32..).zip(&entries) {
            table.entry((Key::Id(*kind), Key::Id(*name))).or_default().push(Data { language: *language, rva: at, size: 1, entry: 0 });
        }
        let versions = table.get(&(Key::Id(16), Key::Id(1))).cloned().unwrap_or_default();
        match choose(Some(&Resources::of(table)), Screen(screen)) {
            Chosen::At(data) => prop_assert!(versions.contains(&data)),
            Chosen::Absent => prop_assert!(versions.is_empty()),
            Chosen::Unmeasured => prop_assert!(screen != 0x409 && !versions.is_empty()),
        }
        prop_assert_eq!(choose(None, Screen(screen)), Chosen::Absent);
        let page = if screen == 0x409 { CodePage::Western } else { CodePage::Japanese };
        prop_assert_eq!(screen_of(page), Screen(screen));
    }
}
