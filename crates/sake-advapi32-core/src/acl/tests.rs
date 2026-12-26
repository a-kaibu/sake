use proptest::prelude::*;

use super::{ALLOWED, DENIED, HEAD, Insertion, Listed, Listing, Plain, Verdict, Wanted, ace_offset, count, information, insert, verdict};

/// 部分が `parts` の SID。
fn sid(parts: &[u32]) -> Vec<u8> {
    let count = u8::try_from(parts.len()).unwrap();
    [1, count, 0, 0, 0, 0, 0, 5].into_iter().chain(parts.iter().flat_map(|part| part.to_le_bytes())).collect()
}

/// どれかの許可か拒みの項目。
fn ace() -> impl Strategy<Value = Vec<u8>> {
    (prop_oneof![Just(ALLOWED), Just(DENIED)], 0u32..0x20, any::<u32>(), proptest::collection::vec(any::<u32>(), 0..6)).prop_map(|(kind, flags, mask, parts)| {
        let plain = Plain { kind, flags, mask };
        plain.ace(plain.flag_byte().unwrap(), &sid(&parts)).unwrap()
    })
}

/// 大きさ 1024 の一覧に `aces` を順に足したもの。
fn filled(aces: &[Vec<u8>]) -> Vec<u8> {
    let mut acl = vec![0; 1024];
    acl[..HEAD].copy_from_slice(&Wanted { size: 1024, revision: 2 }.head().unwrap());
    for ace in aces {
        let grown = insert(&acl, Insertion { index: usize::MAX, list: ace, added: 1, revision: 2 }).unwrap();
        acl[..grown.len()].copy_from_slice(&grown);
    }
    acl
}

proptest! {
    #[test]
    fn a_built_list_is_valid_and_walks_in_order(aces in proptest::collection::vec(ace(), 0..8)) {
        let acl = filled(&aces);
        prop_assert_eq!(verdict(&acl), Verdict::Valid);
        prop_assert_eq!(count(&acl), Some(aces.len()));
        let mut at = HEAD;
        for (index, ace) in aces.iter().enumerate() {
            prop_assert_eq!(ace_offset(&acl, index), Some(at));
            let end = at.checked_add(ace.len()).unwrap();
            prop_assert_eq!(&acl[at..end], &ace[..]);
            at = end;
        }
        prop_assert_eq!(ace_offset(&acl, aces.len()), None);
        let used = information(&acl, 2).unwrap();
        prop_assert_eq!(&used[4..8], &u32::try_from(at).unwrap().to_le_bytes()[..]);
    }

    #[test]
    fn an_inserted_entry_stands_at_its_place(aces in proptest::collection::vec(ace(), 0..6), added in ace(), index in 0usize..8) {
        let mut acl = filled(&aces);
        let grown = insert(&acl, Insertion { index, list: &added, added: 1, revision: 4 }).unwrap();
        acl[..grown.len()].copy_from_slice(&grown);
        let mut expected = aces.clone();
        expected.insert(index.min(aces.len()), added);
        prop_assert_eq!(&acl[HEAD..grown.len()], &expected.concat()[..]);
        prop_assert_eq!(verdict(&acl), Verdict::Valid);
    }

    #[test]
    fn a_listing_counts_the_entries_of_a_run(aces in proptest::collection::vec(ace(), 0..8)) {
        let run = aces.concat();
        let mut listed = Listing::start(u32::try_from(run.len()).unwrap(), 2);
        while let Listed::More(listing) = listed {
            let at = usize::try_from(listing.at()).unwrap();
            listed = listing.take(u32::from_le_bytes(*run[at..].first_chunk().unwrap()));
        }
        prop_assert!(matches!(listed, Listed::Items(items) if usize::from(items) == aces.len()));
    }

    #[test]
    fn any_bytes_are_looked_at(bytes in proptest::collection::vec(any::<u8>(), 0..80), index in 0usize..10, class in 0u32..4) {
        let judged = verdict(&bytes);
        prop_assert!(judged != Verdict::Valid || (bytes.len() >= HEAD && count(&bytes).is_some()));
        if let Some(at) = ace_offset(&bytes, index) {
            prop_assert!(at <= bytes.len());
        }
        if let Some(told) = information(&bytes, class) {
            prop_assert_eq!(told.len(), if class == 1 { 4 } else { 12 });
        }
        if let Some(grown) = insert(&bytes, Insertion { index, list: &bytes, added: 1, revision: 2 }) {
            prop_assert!(grown.len() >= HEAD);
        }
    }
}
