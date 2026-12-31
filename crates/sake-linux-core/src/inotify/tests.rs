use proptest::prelude::*;

use super::{CREATE, DELETE_SELF, Flags, Happening, IGNORED, ISDIR, Instance, MODIFY, MOST_EVENTS, Mask, OPEN, Q_OVERFLOW, Under};
use crate::errno::Errno;

/// 読んだ並びを (番号, 旗, 名前) にする。
fn records(bytes: &[u8]) -> Vec<(i32, u32, Vec<u8>)> {
    let mut rest = bytes;
    let mut out = Vec::new();
    while let Some((head, tail)) = rest.split_first_chunk::<16>() {
        let word = |at: usize| u32::from_le_bytes(head.get(at..at.saturating_add(4)).unwrap().try_into().unwrap());
        let (name, after) = tail.split_at(usize::try_from(word(12)).unwrap());
        out.push((word(0).cast_signed(), word(4), name.iter().copied().take_while(|byte| *byte != 0).collect()));
        rest = after;
    }
    out
}

fn mask(bits: u32) -> Mask {
    Mask::checked(bits).unwrap()
}

fn event(file: Option<u64>, under: Option<(u64, &'static [u8])>, bits: u32) -> Happening<'static, u64> {
    Happening { file, under: under.map(|(directory, name)| Under { directory, name, unlinked: false }), directory: false, bits, cookie: 0 }
}

fn drain(instance: &mut Instance<u64>) -> Vec<(i32, u32, Vec<u8>)> {
    records(&instance.read(usize::MAX).unwrap_or_default())
}

#[test]
fn only_two_flags_start_an_instance() {
    assert!(Flags(0).setup().is_ok_and(|setup| !setup.nonblock && !setup.close_on_exec));
    assert!(Flags(0o4000 | 0o2_000_000).setup().is_ok_and(|setup| setup.nonblock && setup.close_on_exec));
    assert_eq!(Flags(1).setup().err(), Some(Errno::Invalid));
}

#[test]
fn masks_are_checked_as_linux_does() {
    for bad in [0, 0x1000, 0x3000_0001] {
        assert_eq!(Mask::checked(bad).err(), Some(Errno::Invalid));
    }
    assert!(Mask::checked(ISDIR).is_ok());
    let only = mask(0x0100_0001);
    assert!(only.only_directory() && only.follows() && !mask(0x0200_0001).follows());
}

#[test]
fn watching_again_keeps_the_number() {
    let mut instance = Instance::<u64>::default();
    assert_eq!(instance.watch(7, mask(OPEN)), Ok(1));
    assert_eq!(instance.watch(7, mask(0x2000_0000 | MODIFY)), Ok(1));
    instance.happened(event(Some(7), None, OPEN));
    assert_eq!(drain(&mut instance), [(1, OPEN, vec![])]);
    assert_eq!(instance.watch(7, mask(MODIFY)), Ok(1));
    instance.happened(event(Some(7), None, OPEN));
    assert!(drain(&mut instance).is_empty());
    assert_eq!(instance.watch(7, mask(0x1000_0000 | OPEN)), Err(Errno::Exists));
    assert_eq!(instance.watch(8, mask(OPEN)), Ok(2));
}

#[test]
fn an_ignored_watch_says_so_once() {
    let mut instance = Instance::<u64>::default();
    instance.watch(1, mask(DELETE_SELF)).unwrap();
    instance.destroyed(1);
    assert_eq!(drain(&mut instance), [(1, DELETE_SELF, vec![]), (1, IGNORED, vec![])]);
    instance.destroyed(1);
    assert_eq!(instance.unwatch(1), Err(Errno::Invalid));
    assert_eq!(instance.watch(1, mask(OPEN)), Ok(2), "番号はすぐには使い回さない");
    instance.unwatch(2).unwrap();
    assert_eq!(drain(&mut instance), [(2, IGNORED, vec![])]);
}

#[test]
fn the_directory_hears_before_the_file() {
    let mut instance = Instance::<u64>::default();
    instance.watch(1, mask(0xFFF)).unwrap();
    instance.watch(2, mask(0xFFF)).unwrap();
    instance.happened(event(Some(2), Some((1, b"a")), MODIFY));
    instance.happened(event(Some(2), Some((1, b"a")), MODIFY));
    let told = drain(&mut instance);
    assert_eq!(told, [(1, MODIFY, b"a".to_vec()), (2, MODIFY, vec![]), (1, MODIFY, b"a".to_vec()), (2, MODIFY, vec![])], "直前と同じものだけをまとめる");
    instance.happened(Happening { file: None, under: Some(Under { directory: 1, name: b"d", unlinked: false }), directory: true, bits: CREATE, cookie: 0 });
    assert_eq!(drain(&mut instance), [(1, CREATE | ISDIR, b"d".to_vec())]);
    instance.watch(1, mask(0x0400_0000 | MODIFY)).unwrap();
    instance.happened(Happening { file: Some(2), under: Some(Under { directory: 1, name: b"a", unlinked: true }), directory: false, bits: MODIFY, cookie: 0 });
    assert_eq!(drain(&mut instance), [(2, MODIFY, vec![])], "消した名前は、頼めば聞かない");
}

#[test]
fn a_oneshot_watch_hears_once() {
    let mut instance = Instance::<u64>::default();
    instance.watch(1, mask(0x8000_0000 | OPEN)).unwrap();
    instance.happened(event(Some(1), None, OPEN));
    instance.happened(event(Some(1), None, OPEN));
    assert_eq!(drain(&mut instance), [(1, OPEN, vec![]), (1, IGNORED, vec![])]);
}

#[test]
fn a_read_takes_whole_records() {
    let mut instance = Instance::<u64>::default();
    assert_eq!(instance.read(64), Err(Errno::Again));
    instance.watch(1, mask(0xFFF)).unwrap();
    instance.happened(event(None, Some((1, b"abcdefghijklmnop")), CREATE));
    instance.happened(event(Some(1), None, OPEN));
    assert_eq!(instance.read(47), Err(Errno::Invalid));
    assert_eq!(records(&instance.read(63).unwrap()), [(1, CREATE, b"abcdefghijklmnop".to_vec())]);
    assert_eq!(records(&instance.read(16).unwrap()), [(1, OPEN, vec![])]);
}

#[test]
fn a_full_queue_says_it_overflowed() {
    let mut instance = Instance::<u64>::default();
    instance.watch(1, mask(0xFFF)).unwrap();
    for _ in 0..MOST_EVENTS {
        instance.happened(event(Some(1), None, OPEN));
        instance.happened(event(Some(1), None, MODIFY));
    }
    let told = drain(&mut instance);
    assert_eq!(told.len(), MOST_EVENTS + 1);
    assert_eq!(told.last(), Some(&(-1, Q_OVERFLOW, vec![])));
}

proptest! {
    #[test]
    fn records_are_padded_as_linux_does(names in proptest::collection::vec(proptest::collection::vec(1_u8.., 0..40), 0..20), room in 0_usize..400) {
        let mut instance = Instance::<u64>::default();
        instance.watch(1, mask(0xFFF)).unwrap();
        for name in &names {
            instance.happened(Happening { file: None, under: Some(Under { directory: 1, name, unlinked: false }), directory: false, bits: CREATE, cookie: 0 });
        }
        let total = instance.queued_bytes();
        prop_assert_eq!(total % 16, 0);
        let mut all = Vec::new();
        while instance.waiting() {
            match instance.read(room) {
                Ok(part) => {
                    prop_assert!(part.len() <= room && !part.is_empty());
                    all.extend(part);
                }
                Err(error) => {
                    prop_assert_eq!(error, Errno::Invalid);
                    all.extend(instance.read(usize::MAX).unwrap());
                }
            }
        }
        prop_assert_eq!(u64::try_from(all.len()).unwrap(), total);
    }

    #[test]
    fn the_start_flags_are_the_two_bits(bits: u32) {
        let known = bits & !(0o4000 | 0o2_000_000) == 0;
        match Flags(bits).setup() {
            Ok(setup) => prop_assert!(known && setup.nonblock == (bits & 0o4000 != 0) && setup.close_on_exec == (bits & 0o2_000_000 != 0)),
            Err(error) => prop_assert!(!known && error == Errno::Invalid),
        }
    }

    #[test]
    fn a_mask_reads_its_two_bits(events in 1_u32..0x1000, only: bool, unfollowed: bool) {
        let checked = mask(events | if only { 0x0100_0000 } else { 0 } | if unfollowed { 0x0200_0000 } else { 0 });
        prop_assert_eq!(checked.only_directory(), only);
        prop_assert_eq!(checked.follows(), !unfollowed);
    }

    #[test]
    fn only_a_standing_watch_is_removed(files in proptest::collection::vec(0_u64..8, 1..12), number in -2_i32..12) {
        let mut instance = Instance::<u64>::default();
        let mut numbers = std::collections::BTreeSet::new();
        for file in files {
            numbers.insert(instance.watch(file, mask(OPEN)).unwrap());
        }
        prop_assert_eq!(instance.unwatch(number).is_ok(), numbers.contains(&number));
        prop_assert_eq!(instance.unwatch(number), Err(Errno::Invalid));
    }
}
