use proptest::prelude::*;

use super::listed::{Family, Inode, Line, Listing, listed};
use super::{Bases, END, Flock, Layout, range};
use crate::errno::Errno;

fn layouts() -> impl Strategy<Value = Layout> {
    prop_oneof![Just(Layout::Narrow), Just(Layout::Packed), Just(Layout::Wide)]
}

proptest! {
    #[test]
    fn written_records_read_back(layout in layouts(), kind: i16, whence: i16, start in 0_i64..i64::from(i32::MAX), length in 0_i64..i64::from(i32::MAX), pid: i32) {
        let record = Flock { kind, whence, start, length, pid };
        let mut bytes = vec![0xaa; layout.size()];
        layout.write(record, &mut bytes).unwrap();
        prop_assert_eq!(layout.read(&bytes), record);
    }

    #[test]
    fn narrow_fields_refuse_far_starts_and_cap_long_lengths(far in i64::from(i32::MAX).saturating_add(1)..i64::MAX) {
        let record = Flock { kind: 0, whence: 0, start: far, length: 0, pid: 0 };
        let mut bytes = [0; 16];
        prop_assert_eq!(Layout::Narrow.write(record, &mut bytes), Err(Errno::Overflow));
        Layout::Narrow.write(Flock { start: 0, length: far, ..record }, &mut bytes).unwrap();
        prop_assert_eq!(Layout::Narrow.read(&bytes).length, i64::from(i32::MAX));
    }

    #[test]
    fn ranges_stay_in_the_file(whence in 0_i16..4, start: i64, length: i64, position in 0_i64..1000, size in 0_i64..1000) {
        let record = Flock { kind: 0, whence, start, length, pid: 0 };
        let found = range(record, Bases { position, size });
        let base = match whence { 0 => Some(0), 1 => Some(position), 2 => Some(size), _ => None };
        match found {
            Ok((first, last)) => prop_assert!(base.is_some() && first <= last && last <= END),
            Err(refused) => prop_assert!(refused == Errno::Invalid || refused == Errno::Overflow),
        }
        if base.is_none() {
            prop_assert_eq!(found, Err(Errno::Invalid));
        }
    }
}

proptest! {
    // 待っている行は、待たせる鍵の行の後に同じ番号で `->` を付けて並び、行の数は鍵と待つものの数の和。
    #[test]
    fn waiters_follow_their_lock_with_its_number(counts in proptest::collection::vec(0_usize..3, 0..6), number: u64) {
        let line = Line { family: Family::Posix, exclusive: true, pid: Some(1), first: 0, last: END };
        let file = Inode { device: 32, number };
        let listings: Vec<Listing> = counts.iter().map(|&waiting| Listing { line, file, waiters: vec![Line { pid: None, ..line }; waiting] }).collect();
        let text = String::from_utf8(listed(&listings)).unwrap();
        let mut lines = text.lines();
        for (at, &waiting) in (1..).zip(&counts) {
            let at: u64 = at;
            let held = format!("{at}: POSIX  ADVISORY  WRITE 1 00:20:{number} 0 EOF");
            prop_assert_eq!(lines.next(), Some(held.as_str()));
            for _ in 0..waiting {
                let waiter = format!("{at}: -> POSIX  ADVISORY  WRITE -1 00:20:{number} 0 EOF");
                prop_assert_eq!(lines.next(), Some(waiter.as_str()));
            }
        }
        prop_assert_eq!(lines.next(), None);
    }
}
