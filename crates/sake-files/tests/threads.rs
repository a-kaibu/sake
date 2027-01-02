//! `/proc` に見せるスレッドのディレクトリ。

mod common;

use common::SYSTEM;
use sake_files::Links;
use proptest::prelude::*;
use sake_files::store::InMemory;
use sake_files::{Files, Path, Process};

fn stands(files: &mut Files<InMemory>, path: &str) -> bool {
    files.stat(Path::here(path.as_bytes()), Links::Keep).is_ok()
}

proptest! {
    /// スレッドを作って終える順がどうでも、`/proc` にあるのは生きているスレッドだけ。
    #[test]
    fn only_living_threads_are_shown(steps in proptest::collection::vec((3_u32..9, any::<bool>()), 0..40), chosen in 3_u32..9) {
        let mut files = common::files().unwrap();
        let mut living = std::collections::BTreeSet::new();
        for (thread, ends) in steps {
            if ends {
                files.end_thread(thread).unwrap();
                living.remove(&thread);
            } else if living.insert(thread) {
                files.add_thread(Process(2), thread, SYSTEM).unwrap();
            }
        }
        for thread in 3..9 {
            let alive = living.contains(&thread);
            prop_assert_eq!(files.owner_of_thread(thread), if alive { 2 } else { thread });
            prop_assert_eq!(stands(&mut files, &format!("/proc/self/task/{thread}/stat")), alive);
            prop_assert_eq!(stands(&mut files, &format!("/proc/{thread}/stat")), alive);
            prop_assert_eq!(stands(&mut files, &format!("/proc/{thread}/task/2/stat")), alive);
        }
        files.enter_thread(chosen);
        prop_assert_eq!(stands(&mut files, "/proc/thread-self/stat"), living.contains(&chosen));
        files.end_threads(Process(2)).unwrap();
        for thread in 3..9 {
            let shown = stands(&mut files, &format!("/proc/{thread}/stat"));
            prop_assert!(!shown, "{}", thread);
        }
        prop_assert!(stands(&mut files, "/proc/self/task/2/stat"));
    }
}
