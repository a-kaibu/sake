use super::{Decision, Desired, Guarded, Held, MAXIMUM_ALLOWED, Mapping, Member, decide, member};
use proptest::prelude::*;

const FILE: Mapping = Mapping { read: 0x0012_0089, write: 0x0012_0116, execute: 0x0012_00A0, all: 0x001F_01FF };
const EVERYONE: [u8; 12] = [1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0];
const STRANGER: [u8; 16] = [1, 2, 0, 0, 0, 0, 0, 5, 21, 0, 0, 0, 7, 0, 0, 0];

/// Everyone への許可 (偽) と拒み (真) の項目の並びの一覧。
fn list(entries: &[(bool, u32)]) -> Vec<u8> {
    let mut bytes = vec![2, 0, 0, 0, 0, 0, 0, 0];
    for &(deny, mask) in entries {
        bytes.extend_from_slice(&[u8::from(deny), 0, 20, 0]);
        bytes.extend_from_slice(&mask.to_le_bytes());
        bytes.extend_from_slice(&EVERYONE);
    }
    let size = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
    bytes[2..4].copy_from_slice(&size.to_le_bytes());
    bytes[4] = u8::try_from(entries.len()).unwrap_or(u8::MAX);
    bytes
}

fn ask(entries: &[(bool, u32)], desired: u32) -> Decision {
    let dacl = list(entries);
    decide(Guarded { owner: &STRANGER, dacl: Some(&dacl) }, Desired(desired), FILE, false).unwrap_or(Decision::DENIED)
}

/// 旗ごとに、初めに名指した項目が許しならその旗を持つ。
fn first_wins(entries: &[(bool, u32)]) -> u32 {
    (0..21).map(|bit| 1u32 << bit).filter(|bit| entries.iter().find(|(_, mask)| mask & bit != 0).is_some_and(|(deny, _)| !deny)).fold(0, |held, bit| held | bit)
}

proptest! {
    #[test]
    fn each_bit_goes_to_the_first_entry_naming_it(entries in prop::collection::vec((any::<bool>(), 0u32..0x20_0000), 0..6), desired in 0u32..0x20_0000) {
        let held = first_wins(&entries);
        prop_assert_eq!(ask(&entries, MAXIMUM_ALLOWED), Decision::of(Held(held), Desired(MAXIMUM_ALLOWED)));
        prop_assert_eq!(ask(&entries, desired), Decision::of(Held(held), Desired(desired)));
    }

    #[test]
    fn elevation_only_changes_the_administrators(sid in prop::collection::vec(any::<u8>(), 0..24)) {
        let (limited, elevated) = (member(&sid, false), member(&sid, true));
        let expected = match limited {
            Some(Member::DenyOnly) => Some(Member::Yes),
            other => other,
        };
        prop_assert_eq!(elevated, expected);
    }

    #[test]
    fn no_list_grants_what_is_asked(desired in 1u32..0x20_0000) {
        let answer = decide(Guarded { owner: &STRANGER, dacl: None }, Desired(desired), FILE, false);
        prop_assert_eq!(answer, Ok(Decision { granted: desired, status: true }));
    }
}
