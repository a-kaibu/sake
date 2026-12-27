use proptest::prelude::*;

use super::*;

/// 項目の並びの値。
fn value(entries: &[(u16, u16, u32)]) -> Vec<u8> {
    let mut value = VERSION.to_le_bytes().to_vec();
    for &(tag, rights, id) in entries {
        value.extend_from_slice(&tag.to_le_bytes());
        value.extend_from_slice(&rights.to_le_bytes());
        value.extend_from_slice(&id.to_le_bytes());
    }
    value
}

proptest! {
    #[test]
    fn the_three_entries_are_the_mode(owner in 0..8_u16, group in 0..8_u16, other in 0..8_u16) {
        let entries = [(OWNER, owner, u32::MAX), (GROUP, group, u32::MAX), (OTHER, other, u32::MAX)];
        prop_assert_eq!(parse(&value(&entries)), Ok(AccessList::Mode((owner << 6) | (group << 3) | other)));
    }

    #[test]
    fn named_entries_need_a_mask(user in 0..1000_u32, group in 0..1000_u32, masked in any::<bool>()) {
        let mut entries = vec![(OWNER, 6, u32::MAX), (NAMED_USER, 4, user), (GROUP, 4, u32::MAX), (NAMED_GROUP, 0, group)];
        if masked {
            entries.push((MASK, 4, u32::MAX));
        }
        entries.push((OTHER, 0, u32::MAX));
        prop_assert_eq!(parse(&value(&entries)), if masked { Ok(AccessList::Extended) } else { Err(Refusal::Invalid) });
    }

    #[test]
    fn a_cut_value_is_refused(cut in 0..28_usize) {
        let whole = value(&[(OWNER, 6, u32::MAX), (GROUP, 4, u32::MAX), (OTHER, 4, u32::MAX)]);
        let part = whole.get(..cut).unwrap_or(&[]);
        let expected = match cut {
            0..4 => Err(Refusal::Invalid),
            4 => Ok(AccessList::Empty),
            _ => Err(Refusal::Invalid),
        };
        prop_assert_eq!(parse(part), expected);
    }
}
