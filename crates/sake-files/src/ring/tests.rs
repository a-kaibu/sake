use proptest::prelude::*;

use super::*;
use crate::tests::files;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_ring_hears_its_watched(queued: bool, writes in 1_usize..4) {
        let mut files = files();
        let (_, ring) = files.ring_open().unwrap();
        let (read, write) = files.pipe().unwrap();
        let description = files.description_number(read).unwrap();
        let watched = RingWatched { description, serial: 7 };
        files.ring_watch(ring, watched, 1, queued).unwrap();
        let expected: Vec<Heard> = if queued { vec![Heard { serial: 7, key: None }] } else { Vec::new() };
        prop_assert_eq!(files.ring_woken(ring), expected);
        prop_assert!(files.ring_woken(ring).is_empty());
        for _ in 0..writes {
            files.write(write, b"a").unwrap();
        }
        let key = (writes == 1).then_some(0x41);
        prop_assert_eq!(files.ring_woken(ring), vec![Heard { serial: 7, key }]);
        files.ring_unwatch(ring, watched);
        files.write(write, b"a").unwrap();
        prop_assert!(files.ring_woken(ring).is_empty());
        // 輪を待つ見張りは、答えを置くと起きる。
        let (_, other) = files.ring_open().unwrap();
        let (fd, target) = files.ring_open().unwrap();
        let of_ring = RingWatched { description: files.description_number(fd).unwrap(), serial: 9 };
        files.ring_watch(other, of_ring, 1, false).unwrap();
        files.ring_posted(target);
        prop_assert_eq!(files.ring_woken(other), vec![Heard { serial: 9, key: Some(0x41) }]);
        // 閉じた輪の見張りは無い。
        files.close(fd).unwrap();
        prop_assert!(files.ring_woken(target).is_empty());
    }
}
