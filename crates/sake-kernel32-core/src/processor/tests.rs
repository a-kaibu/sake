use proptest::prelude::*;
use sake_winapi::word::Word;

use super::legacy::{BYTES, table};
use super::{Asked, Query, answer, asked};

/// 全ての種類。
const ALL: [Asked; 9] = [Asked::Cores, Asked::Nodes, Asked::Caches, Asked::Packages, Asked::Groups, Asked::Dies, Asked::NodesEx, Asked::Modules, Asked::All];

/// `at` からの 32 ビットの欄。
fn word(bytes: &[u8], at: usize) -> Option<u32> {
    bytes.get(at..)?.first_chunk().copied().map(u32::from_le_bytes)
}

proptest! {
    #[test]
    fn only_the_listed_relationships_are_known(relationship in prop_oneof![0u32..10, Just(0xFFFF), any::<u32>()]) {
        prop_assert_eq!(asked(relationship).is_some(), relationship <= 7 || relationship == 0xFFFF);
    }

    #[test]
    fn records_fill_the_needed_length(kind in prop::sample::select(ALL.to_vec()), wide: bool, capacity in prop_oneof![0u32..2000, any::<u32>()]) {
        let width = if wide { Word::Wide } else { Word::Narrow };
        let whole = answer(Query { asked: kind, width, capacity: u32::MAX });
        let got = answer(Query { asked: kind, width, capacity });
        prop_assert_eq!(got.need, whole.need);
        prop_assert_eq!(got.fits, capacity >= whole.need);
        let mut end = 0_u32;
        for (at, bytes) in &whole.writes {
            prop_assert_eq!(*at, end);
            let size = word(bytes, 4);
            prop_assert!(size.is_some_and(|size| usize::try_from(size).is_ok_and(|size| bytes.len() <= size)));
            end = end.saturating_add(size.into_iter().sum());
        }
        prop_assert_eq!(end, whole.need);
        if got.fits {
            prop_assert_eq!(&got.writes, &whole.writes);
        } else if wide {
            prop_assert!(got.writes.is_empty());
        } else {
            prop_assert!(whole.writes.starts_with(&got.writes));
            prop_assert!(got.writes.iter().all(|(at, bytes)| at.saturating_add(word(bytes, 4).into_iter().sum()) <= capacity));
        }
    }

    #[test]
    fn the_old_table_covers_the_processors(at in 0usize..19) {
        let bytes = table();
        prop_assert_eq!(u32::try_from(bytes.len()).ok(), Some(BYTES));
        let mask = word(&bytes, at.saturating_mul(24));
        prop_assert!(mask.is_some_and(|mask| mask != 0 && mask <= 0xF));
    }
}

proptest::proptest! {
    /// 系列とリビジョンは 16 ビットに収まり、ステッピングは署名の下の 4 ビット。
    #[test]
    fn a_signature_names_its_family(signature in proptest::prelude::any::<u32>()) {
        let (level, revision) = super::level_and_revision(signature);
        proptest::prop_assert!(level <= 0x10E);
        proptest::prop_assert_eq!(u32::from(revision) & 0xF, signature & 0xF);
    }
}
