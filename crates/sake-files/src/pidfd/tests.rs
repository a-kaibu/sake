use proptest::prelude::*;

use crate::tests::files;
use crate::{Refusal, Status};

proptest! {
    #[test]
    fn a_process_descriptor_is_readable_after_the_end(pid in 1u32..100, other in 100u32..200, already in any::<bool>()) {
        let mut files = files();
        let fd = files.process_open(pid, already, Status::NONE).unwrap();
        prop_assert_eq!(files.process_of(fd), Ok(pid));
        prop_assert_eq!(files.ready(fd).unwrap().read, already);
        files.process_ended(other);
        prop_assert_eq!(files.ready(fd).unwrap().read, already);
        files.process_ended(pid);
        prop_assert!(files.ready(fd).unwrap().read);
        files.close(fd).unwrap();
        prop_assert_eq!(files.process_of(fd), Err(Refusal::BadDescriptor.into()));
    }
}
