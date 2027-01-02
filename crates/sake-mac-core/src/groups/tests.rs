use proptest::prelude::*;
use sake_num::Clamped as _;

use super::{GROUPS, SIZE, group, written};
use crate::accounts::Room;

/// macOS の記録 (kikizake の mac/objc/accounts.m)。`groupfits` は入る最も小さい入れ物。
const FITS: [(&[u8], u64); 2] = [(b"wheel", 29), (b"daemon", 30)];

#[test]
fn the_smallest_room_is_the_recorded_one() {
    for (name, fits) in FITS {
        let found = group(name).unwrap();
        assert_eq!(written(&found, Room { at: 0, size: fits.saturating_sub(1) }), None);
        assert!(written(&found, Room { at: 0, size: fits }).is_some());
    }
}

/// 番地 `at` から、0 で終わる文字列。
fn text(strings: &[u8], at: usize) -> &[u8] {
    let rest = &strings[at..];
    &rest[..rest.iter().position(|&byte| byte == 0).unwrap()]
}

proptest! {
    #[test]
    fn only_three_groups_exist(name in prop_oneof![Just(b"wheel".to_vec()), Just(b"daemon".to_vec()), Just(b"staff".to_vec()), prop::collection::vec(any::<u8>(), 0..8)]) {
        let known = [&b"wheel"[..], b"daemon", b"staff"].contains(&name.as_slice());
        prop_assert_eq!(group(&name).is_some(), known);
    }

    /// 書いた番地をたどると、元の名前と所属が読める。
    #[test]
    fn the_entry_points_into_the_room(which in 0..GROUPS.len(), at in 0_u64..1 << 47, size in 0_u64..100) {
        let found = GROUPS[which];
        // (名前と終わりの 0、`*` と 0、番地の列、所属の名前)
        let pointers = core::iter::repeat_n(8, found.members.len()).chain([8]);
        let names = found.members.iter().map(|member| member.len().saturating_add(1));
        let needed: usize = [found.name.len().saturating_add(1), 2].into_iter().chain(pointers).chain(names).sum();
        let needed = u64::clamped(needed);
        let Some(done) = written(&found, Room { at, size }) else {
            prop_assert!(size < needed);
            return Ok(());
        };
        prop_assert!(size >= needed);
        prop_assert_eq!(u64::clamped(done.strings.len()), needed);
        prop_assert_eq!(done.entry.len(), SIZE);
        let word = |bytes: &[u8], at: usize| u64::from_le_bytes(*bytes[at..].first_chunk().unwrap());
        let into = |pointer: u64| usize::clamped(pointer.saturating_sub(at));
        prop_assert_eq!(text(&done.strings, into(word(&done.entry, 0))), found.name);
        prop_assert_eq!(text(&done.strings, into(word(&done.entry, 8))), b"*");
        prop_assert_eq!(word(&done.entry, 16), u64::from(found.number));
        let list = into(word(&done.entry, 24));
        for (index, member) in found.members.iter().enumerate() {
            prop_assert_eq!(text(&done.strings, into(word(&done.strings, list.saturating_add(index.saturating_mul(8))))), *member);
        }
        prop_assert_eq!(word(&done.strings, list.saturating_add(found.members.len().saturating_mul(8))), 0);
    }
}
