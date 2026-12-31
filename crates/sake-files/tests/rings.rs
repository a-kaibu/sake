//! 輪の記述子が、開いている間だけ輪の番号を指すこと。

mod common;

#[cfg(test)]
mod rings {
    use std::collections::BTreeMap;

    use proptest::prelude::*;
    use sake_files::{Failure, Refusal};

    use crate::common::files;

    proptest! {
        #[test]
        fn a_descriptor_names_its_ring_until_the_last_close(steps in proptest::collection::vec((0_u8..3, 0_usize..8), 1..24)) {
            let mut files = files().unwrap();
            let bad = Failure::Refused(Refusal::BadDescriptor);
            // 開いている記述子ごとの輪の番号。
            let mut open: BTreeMap<i32, u64> = BTreeMap::new();
            for (step, pick) in steps {
                let chosen = pick.checked_rem(open.len()).and_then(|at| open.iter().nth(at)).map(|(fd, id)| (*fd, *id));
                match (step, chosen) {
                    (0, Some((fd, _))) => {
                        files.close(fd).unwrap();
                        open.remove(&fd);
                        prop_assert_eq!(files.ring_of(fd), Err(bad));
                    }
                    (1, Some((fd, id))) => {
                        let copy = files.duplicate(fd, 0.., false).unwrap();
                        open.insert(copy, id);
                    }
                    _ => {
                        let (fd, id) = files.ring_open().unwrap();
                        prop_assert!(open.values().all(|other| *other != id));
                        open.insert(fd, id);
                    }
                }
                for (fd, id) in &open {
                    prop_assert_eq!(files.ring_of(*fd), Ok(*id));
                }
                let mut held: Vec<u64> = open.values().copied().collect();
                held.sort_unstable();
                held.dedup();
                prop_assert_eq!(files.rings(), held);
            }
            // 輪でない記述子は、輪の番号を持たない。
            let (read, write) = files.pipe().unwrap();
            for fd in [read, write] {
                prop_assert_eq!(files.ring_of(fd), Err(Failure::Refused(Refusal::NotSupported)));
            }
        }
    }
}
