use proptest::prelude::*;

use crate::Onto;
use crate::tests::files;

proptest! {
    #[test]
    fn keeping_only_closes_the_rest(made in prop::collection::vec(3i32..12, 0..6), kept in prop::collection::vec(0i32..12, 0..6)) {
        let mut files = files();
        let (read, write) = files.pipe().unwrap();
        for &to in &made {
            files.duplicate_to(read, Onto(to)).unwrap();
        }
        let open = [read, write].into_iter().chain(made.iter().copied()).collect::<Vec<_>>();
        files.keep_only(|fd| kept.contains(&fd)).unwrap();
        for fd in 0..12 {
            prop_assert_eq!(files.closes_on_exec(fd).is_ok(), open.contains(&fd) && kept.contains(&fd));
        }
    }
}
