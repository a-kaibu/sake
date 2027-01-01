//! 輪の登録の表に置く開いたもの。

#[cfg(test)]
mod common;

#[cfg(test)]
mod registrable {
    use proptest::prelude::*;

    use crate::common;
    use sake_files::{Counting, Status};

    proptest! {
        #[test]
        fn a_registered_description_outlives_its_descriptors(copies in 0_usize..4, initial in 1..u32::MAX) {
            let mut files = common::files().unwrap();
            let fd = files.counter(initial, Counting::Whole, Status::NONBLOCK, false).unwrap();
            let held = files.hold_registrable(fd).unwrap();
            prop_assert_eq!(files.description_number(fd).ok(), Some(held));
            let mut open = vec![fd];
            for _ in 0..copies {
                open.push(files.duplicate(fd, 0.., false).unwrap());
            }
            for other in open {
                files.close(other).unwrap();
            }
            prop_assert!(files.hold_registrable(fd).is_err());
            let lent = files.lend(held).unwrap();
            prop_assert_eq!(files.take_count(lent).ok(), Some(u64::from(initial)));
            files.unlend().unwrap();
            files.unhold(held).unwrap();
        }
    }
}
