use sake_winapi::word::Word;
use proptest::prelude::*;

use super::{Entry, Explicit, Inheritance, Mode, ObjectsAndName, ObjectsAndSid, Old, Position, Trustee, merged};
use crate::acl::{Verdict, verdict};

/// 持ち主の幾つか。
fn trustee() -> impl Strategy<Value = Trustee> {
    (prop_oneof![Just("Everyone"), Just("SYSTEM"), Just("CURRENT_USER")], proptest::option::of(prop_oneof![Just(0u8), Just(1u8)])).prop_map(|(name, object)| Trustee {
        object: object.map(|present| if present == 0 { vec![0; 4] } else { [1, 0, 0, 0].into_iter().chain([present; 16]).collect() }),
        ..Trustee::named(name).unwrap()
    })
}

/// どれかの項目。
fn entry() -> impl Strategy<Value = Entry> {
    (any::<u32>(), 1u32..=6, 0u32..=0x1F, trustee()).prop_map(|(mask, mode, flags, trustee)| Entry { mask, mode: Mode::of(mode).unwrap(), inheritance: Inheritance::of(flags).unwrap(), trustee })
}

fn entries() -> impl Strategy<Value = Vec<Entry>> {
    proptest::collection::vec(entry(), 0..8)
}

proptest! {
    #[test]
    fn the_result_is_a_valid_list_of_the_size_in_its_head(first in entries(), second in entries()) {
        let old = merged(Old(None), &first).unwrap();
        prop_assert_eq!(verdict(&old), Verdict::Valid);
        let grown = merged(Old(Some(&old)), &second).unwrap();
        prop_assert_eq!(verdict(&grown), Verdict::Valid);
        prop_assert_eq!(usize::from(u16::from_le_bytes([grown[2], grown[3]])), grown.len());
    }

    #[test]
    fn revoking_every_trustee_leaves_no_allow_or_audit(first in entries()) {
        let old = merged(Old(None), &first).unwrap();
        let revokes: Vec<Entry> = first.iter().map(|entry| Entry { mode: Mode::Revoke, inheritance: Inheritance::of(0).unwrap(), ..entry.clone() }).collect();
        let left = merged(Old(Some(&old)), &revokes).unwrap();
        // 引き継いだ項目は作らないので、残るのは拒みだけ。
        let count = u16::from_le_bytes([left[4], left[5]]);
        let mut at = 8;
        for _ in 0..count {
            prop_assert!(matches!(left[at], 1 | 6));
            let header: [u8; 4] = *left[at..].first_chunk().unwrap();
            at = at.checked_add(usize::from(u16::from_le_bytes([header[2], header[3]]))).unwrap();
        }
    }

    #[test]
    fn a_second_set_replaces_the_first(mask in 1u32.., later in 1u32.., trustee in trustee()) {
        let set = |mask| Entry { mask, mode: Mode::Set, inheritance: Inheritance::of(0).unwrap(), trustee: trustee.clone() };
        let old = merged(Old(None), &[set(mask)]).unwrap();
        prop_assert_eq!(merged(Old(Some(&old)), &[set(later)]), merged(Old(None), &[set(later)]));
    }

    #[test]
    fn any_old_bytes_are_looked_at(bytes in proptest::collection::vec(any::<u8>(), 0..80), list in entries()) {
        if let Some(acl) = merged(Old(Some(&bytes)), &list) {
            prop_assert!(acl.len() >= 8);
        }
    }

    #[test]
    fn numbers_outside_the_known_ones_are_refused(mode in any::<u32>(), bits in any::<u32>()) {
        prop_assert_eq!(Mode::of(mode).is_some(), (1..=6).contains(&mode));
        prop_assert_eq!(Inheritance::of(bits).is_some(), bits <= 0x1F);
    }

    #[test]
    fn the_structures_give_their_fields(words in any::<[u32; 12]>(), list in any::<u32>(), index in 0u32..100, width in prop::sample::select(&Word::EACH)) {
        let mut bytes = [0; 48];
        for (chunk, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(words) {
            chunk.copy_from_slice(&word.to_le_bytes());
        }
        let joined = |at: usize| u64::from(words[at]) | if width.is_wide() { u64::from(words[at.saturating_add(1)]) << 32 } else { 0 };
        let read = Explicit::read(&bytes, width);
        let (operation, form, name) = if width.is_wide() { (6, 7, 10) } else { (4, 5, 7) };
        prop_assert_eq!((read.mask, read.mode, read.inheritance, read.operation, read.form, read.name), (words[0], words[1], words[2], words[operation], words[form], joined(name)));
        let size = Explicit::bytes(width);
        prop_assert_eq!(size, if width.is_wide() { 48 } else { 32 });
        prop_assert_eq!(Explicit::at(list, Position(index), width), list.wrapping_add(index.wrapping_mul(size)));
        let guids: usize = [words[0] & 1, words[0] & 2].iter().filter(|&&bit| bit != 0).map(|_| 16).sum();
        let typed = ObjectsAndSid::read(&bytes, width);
        let (part, sid) = typed.split();
        prop_assert_eq!(part.len(), guids.saturating_add(4));
        prop_assert_eq!(sid, joined(if width.is_wide() { 10 } else { 9 }));
        let named = ObjectsAndName::read(&bytes, width);
        prop_assert_eq!(named.split().1, joined(if width.is_wide() { 6 } else { 4 }));
        prop_assert_eq!(named.names_type(), words[0] & 3 != 0);
        prop_assert_eq!(ObjectsAndSid::sid_field(list, width), list.wrapping_add(if width.is_wide() { 40 } else { 36 }));
    }

    #[test]
    fn an_unknown_name_has_no_trustee(name in "[a-z]{20,30}") {
        prop_assert_eq!(Trustee::named(&name), None);
    }
}
