use proptest::prelude::*;

use crate::tests::files;
use crate::{Listening, Refusal};

proptest! {
    #[test]
    fn a_listener_shows_what_it_was_told(id in 0u64..100, read in any::<bool>(), write in any::<bool>(), hung in any::<bool>()) {
        let mut files = files();
        let fd = files.listener_open(id).unwrap();
        prop_assert_eq!(files.listener_of(fd), Ok(id));
        prop_assert!(files.listener_alive(id));
        let idle = files.ready(fd).unwrap();
        prop_assert!(!idle.read && !idle.write && !idle.ended);
        files.listener_ready(id, Listening { read, write, hung });
        let ready = files.ready(fd).unwrap();
        prop_assert_eq!((ready.read, ready.write, ready.ended), (read, write, hung));
        files.close(fd).unwrap();
        prop_assert!(!files.listener_alive(id));
        prop_assert_eq!(files.listener_of(fd), Err(Refusal::BadDescriptor.into()));
        files.listener_ready(id, Listening { read, write, hung });
        prop_assert!(!files.listener_alive(id));
    }
}
