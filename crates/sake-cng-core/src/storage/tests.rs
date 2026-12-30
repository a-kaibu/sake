use proptest::prelude::*;
use sake_ordered::BTreeSet;

use crate::{Placed, Pointers};
use super::{ALGORITHMS, BAD_FLAGS, Enumeration, INVALID_HANDLE, NOT_FOUND, NOT_SUPPORTED, PROVIDERS, SUCCESS, StorageProviders, flags_accepted, listed, listing, open_status, provider_listing, supported_status};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn pointers() -> impl Strategy<Value = Pointers> {
    prop_oneof![Just(Pointers::Four), Just(Pointers::Eight)]
}

/// `bytes` の `at` にある番地の欄。
fn pointer(bytes: &[u8], at: usize, pointers: Pointers) -> u64 {
    let mut full = [0; 8];
    full[..pointers.size()].copy_from_slice(&bytes[at..at.saturating_add(pointers.size())]);
    u64::from_le_bytes(full)
}

fn flags() -> impl Strategy<Value = u32> {
    prop_oneof![Just(0), Just(0x40), Just(1), Just(0x80), any::<u32>()]
}

fn names() -> impl Strategy<Value = String> {
    prop_oneof![
        proptest::sample::select(ALGORITHMS.iter().map(|row| row.name).collect::<Vec<_>>()).prop_map(str::to_owned),
        proptest::sample::select(ALGORITHMS.iter().map(|row| row.name.to_ascii_lowercase()).collect::<Vec<_>>()),
        "[A-Za-z0-9_-]{0,20}",
    ]
}

/// 開く・閉じる・尋ねるの一つ。閉じる相手は、それまでに渡した番号。
#[derive(Debug, Clone)]
enum Call {
    Open,
    Free(prop::sample::Index),
    FreeNull,
}

fn calls() -> impl Strategy<Value = Vec<Call>> {
    proptest::collection::vec(prop_oneof![Just(Call::Open), any::<prop::sample::Index>().prop_map(Call::Free), Just(Call::FreeNull)], 0..40)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]
    /// 提供者の並びは、置いた番地から数えた名前の番地と NULL のコメントと、その名前。
    #[test]
    fn a_provider_listing_reads_back_from_its_base(base in 0u32..0xFFFF_0000, pointers in pointers()) {
        let bytes = provider_listing(Placed { base, pointers }).unwrap();
        for (number, name) in PROVIDERS.iter().enumerate() {
            let head = number.saturating_mul(pointers.size().saturating_mul(2));
            prop_assert_eq!(pointer(&bytes, head.saturating_add(pointers.size()), pointers), 0);
            let start = usize::try_from(pointer(&bytes, head, pointers).checked_sub(u64::from(base)).unwrap()).unwrap();
            let expected: Vec<u8> = name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
            prop_assert_eq!(&bytes[start..start.saturating_add(expected.len())], &expected[..]);
        }
    }


    #[test]
    fn only_the_silent_flag_is_accepted(flags in flags()) {
        prop_assert_eq!(flags_accepted(flags), flags == 0 || flags == 0x40);
    }

    #[test]
    fn open_answers_by_name_then_flags(upper in any::<bool>(), known in any::<bool>(), flags in flags()) {
        let software = "Microsoft Software Key Storage Provider";
        let name = if known { if upper { software.to_ascii_uppercase() } else { software.to_ascii_lowercase() } } else { format!("{software}x") };
        let expected = if !known { NOT_FOUND } else if flags == 0 || flags == 0x40 { SUCCESS } else { BAD_FLAGS };
        prop_assert_eq!(open_status(Some(&wide(&name)), flags), expected);
        let unnamed = if flags == 0 || flags == 0x40 { SUCCESS } else { BAD_FLAGS };
        prop_assert_eq!(open_status(None, flags), unnamed);
        prop_assert_eq!(open_status(Some(&[]), flags), unnamed);
    }

    #[test]
    fn a_name_is_supported_exactly_when_listed(name in names(), flags in flags()) {
        let expected = if flags != 0 && flags != 0x40 {
            BAD_FLAGS
        } else if ALGORITHMS.iter().any(|row| row.name == name) {
            SUCCESS
        } else {
            NOT_SUPPORTED
        };
        prop_assert_eq!(supported_status(&wide(&name), flags), expected);
    }

    #[test]
    fn listing_keeps_the_rows_sharing_an_operation(operations in prop_oneof![0..0x200_u32, any::<u32>()], flags in flags()) {
        let shares = |row_operations: u32| operations == 0 || (0..32).any(|bit| row_operations >> bit & operations >> bit & 1 == 1);
        // 鍵の交換の行 (名前が DH か ECDH で始まる) は、秘密の共有 (8) だけで選ばれる。
        let selecting = |row: &&super::StorageAlgorithm| if row.name == "DH" || row.name.starts_with("ECDH") { 8 } else { row.operations };
        let expected: Vec<_> = ALGORITHMS.iter().filter(|row| shares(selecting(row))).collect();
        match listed(Enumeration { operations, flags }) {
            Ok(found) => prop_assert_eq!(found, expected),
            Err(status) if flags != 0 && flags != 0x40 => prop_assert_eq!(status, BAD_FLAGS),
            Err(status) => prop_assert!(expected.is_empty() && status == NOT_SUPPORTED),
        }
    }

    #[test]
    fn a_listing_reads_back_from_its_base(operations in 0..0x100_u32, base in prop_oneof![0x1000..0x8000_0000_u32, (u32::MAX.saturating_sub(2000))..u32::MAX], pointers in pointers()) {
        let Ok(rows) = listed(Enumeration { operations, flags: 0 }) else { return Ok(()) };
        let Some(bytes) = listing(&rows, Placed { base, pointers }) else {
            prop_assert!(u64::from(base).saturating_add(2000) > u64::from(u32::MAX));
            return Ok(());
        };
        let word = |at: usize| {
            let four: [u8; 4] = bytes.get(at..).and_then(|rest| rest.first_chunk()).copied().expect("並びの中の語");
            u32::from_le_bytes(four)
        };
        for (index, row) in rows.iter().enumerate() {
            let entry = index.saturating_mul(if pointers == Pointers::Four { 16 } else { 24 });
            let field = |number: usize| word(entry.saturating_add(pointers.size()).saturating_add(number.saturating_mul(4)));
            prop_assert_eq!((field(0), field(1), field(2)), (row.class, row.operations, 0));
            let start = pointer(&bytes, entry, pointers).checked_sub(u64::from(base)).and_then(|at| usize::try_from(at).ok()).expect("並びの中");
            let (pairs, _) = bytes.get(start..).expect("名前の始まり").as_chunks::<2>();
            let units: Vec<u16> = pairs.iter().map(|pair| u16::from_le_bytes(*pair)).take_while(|unit| *unit != 0).collect();
            prop_assert_eq!(units, wide(row.name));
        }
    }

    #[test]
    fn providers_match_a_set_model(calls in calls()) {
        let mut table = StorageProviders::default();
        let mut issued = Vec::new();
        let mut open = BTreeSet::new();
        for call in calls {
            match call {
                Call::Open => {
                    let handle = table.open().expect("40 回では尽きない");
                    prop_assert!(handle != 0 && !issued.contains(&handle));
                    issued.push(handle);
                    open.insert(handle);
                }
                Call::Free(at) if !issued.is_empty() => {
                    let handle = issued[at.index(issued.len())];
                    prop_assert_eq!(table.free(handle), open.remove(&handle).then_some(SUCCESS));
                }
                Call::Free(_) | Call::FreeNull => prop_assert_eq!(table.free(0), Some(INVALID_HANDLE)),
            }
            prop_assert!(issued.iter().all(|handle| table.holds(*handle) == open.contains(handle)));
        }
    }
}
