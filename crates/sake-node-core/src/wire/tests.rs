//! 番号とバイトの形を、書いた側から読み戻す。

use proptest::prelude::*;

use super::*;

/// JavaScript の側の書き方 (node/runtime/namespace.mjs の list)。
fn written(listed: &[Listed]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for Listed { name, kind } in listed {
        bytes.extend(u32::try_from(name.as_bytes().len()).unwrap().to_le_bytes());
        bytes.extend(name.as_bytes());
        let (kind, len) = match kind {
            ListedKind::File { len } => (0, *len),
            ListedKind::Directory => (1, 0),
        };
        bytes.push(kind);
        bytes.extend(len.to_le_bytes());
    }
    bytes
}

fn listed() -> impl Strategy<Value = Listed> {
    ("[a-zあ-ん]{1,6}", proptest::option::of(any::<u64>())).prop_map(|(name, len)| Listed { name: Wtf8::from(name.as_str()), kind: len.map_or(ListedKind::Directory, |len| ListedKind::File { len }) })
}

fn error() -> impl Strategy<Value = StorageError> {
    proptest::sample::select(StorageError::ALL.to_vec())
}

fn opening_ways() -> impl Strategy<Value = OpenHow> {
    (any::<[bool; 3]>(), proptest::sample::select(vec![Create::Never, Create::IfMissing, Create::New])).prop_map(|([read, write, truncate], create)| OpenHow { read, write, create, truncate })
}

fn relocations() -> impl Strategy<Value = Relocation> {
    (proptest::sample::select(vec![Relocate::Move, Relocate::Copy, Relocate::Reserve]), any::<bool>()).prop_map(|(how, replace)| Relocation { how, replace })
}

fn changes() -> impl Strategy<Value = Change> {
    proptest::sample::select(vec![Change::CreateDirectory, Change::RemoveDirectory, Change::RemoveFile, Change::CreateTree])
}

proptest! {
    #[test]
    fn every_failure_comes_back_from_its_number(error in error(), any in any::<i64>()) {
        let code = error.code().get();
        prop_assert_eq!(settled(i32::try_from(code).unwrap()), Err(error));
        prop_assert_eq!(amount(i64::from(code).wrapping_neg()), Err(error));
        prop_assert_eq!(amount(any).ok(), u64::try_from(any).ok());
        prop_assert_eq!(settled(0), Ok(()));
    }

    #[test]
    fn an_unknown_number_is_a_failure_that_stops(code in prop_oneof![Just(i32::MIN), -1000..0, 1000..i32::MAX]) {
        prop_assert_eq!(settled(code), Err(StorageError::Failed));
        prop_assert_eq!(amount(i64::MIN), Err(StorageError::Failed));
    }

    /// 番号の印は node/runtime/namespace.mjs が読むもの。
    #[test]
    fn different_ways_have_different_numbers(how in opening_ways(), change in (changes(), changes()), relocation in relocations()) {
        let bits = opening(how);
        prop_assert_eq!((bits & 1 != 0, bits & 2 != 0, bits & 4 != 0), (how.read, how.write, how.truncate));
        prop_assert_eq!((bits & 8 != 0, bits & 16 != 0), (how.create == Create::IfMissing, how.create == Create::New));
        prop_assert_eq!(changing(change.0) == changing(change.1), change.0 == change.1);
        let bits = relocating(relocation);
        prop_assert_eq!((bits & 1 != 0, bits & 2 != 0, bits & 4 != 0), (relocation.how != Relocate::Move, relocation.replace, relocation.how == Relocate::Reserve));
    }

    #[test]
    fn a_file_with_no_names_is_a_directory(node in any::<u64>(), links in prop_oneof![Just(0u32), any::<u32>()]) {
        let mut bytes = [0; 12];
        bytes[..8].copy_from_slice(&node.to_le_bytes());
        bytes[8..].copy_from_slice(&links.to_le_bytes());
        prop_assert_eq!(identity(bytes), if links == 0 { None } else { Some(FileIdentity { node, links }) });
    }

    #[test]
    fn a_path_is_split_back_into_its_names(parts in proptest::collection::vec("[a-zあ-ん.]{1,6}", 0..5)) {
        let bytes = names(&HostPath::new(parts.iter().map(|part| Wtf8::from(part.as_str())).collect()));
        let split: Vec<&[u8]> = bytes.split(|byte| *byte == 0).filter(|part| !part.is_empty()).collect();
        prop_assert_eq!(split, parts.iter().map(String::as_bytes).collect::<Vec<_>>());
    }

    #[test]
    fn a_listing_is_read_back_and_a_cut_one_is_refused(all in proptest::collection::vec(listed(), 1..5), cut in 1usize..13) {
        let bytes = written(&all);
        prop_assert_eq!(listing(&bytes[..bytes.len().saturating_sub(cut)]), None);
        prop_assert_eq!(listing(&bytes), Some(all));
    }

    #[test]
    fn a_loaded_word_keeps_only_its_bytes(bytes in any::<[u8; 4]>(), len in 0u32..9) {
        let expected = matches!(len, 1 | 2 | 4).then(|| bytes.iter().take(usize::try_from(len).unwrap()).rev().fold(0u32, |value, byte| value << 8 | u32::from(*byte)));
        prop_assert_eq!(Width::of(len).map(|width| width.read(bytes)), expected);
    }

    #[test]
    fn an_address_is_its_two_halves(address in any::<u64>()) {
        let (low, high) = halves(Addr64::new(address));
        prop_assert_eq!(u64::from(high) << 32 | u64::from(low), address);
    }
}
