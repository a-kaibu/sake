use proptest::prelude::*;

use super::*;
use crate::tests::files;
use crate::{Access, Interest};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn an_outside_port_is_watched(outside in 0u32..8, edge: bool) {
        let mut files = files();
        files.attach(10, outside, Access::Read).unwrap();
        let poll = files.epoll_open(false).unwrap();
        prop_assert_eq!(files.epoll_asks(poll, outside), Ok(None));
        let quiet = |_: Happening| 0;
        let readable = |happening: Happening| u32::from(matches!(happening, Happening::Outside(_)));
        let events = if edge { 0x8000_0001 } else { 1 };
        files.epoll_set(Watch { epoll: poll, fd: 10 }, Interest { events, data: 3 }, quiet).unwrap();
        prop_assert!(files.epoll_asks(poll, outside).unwrap().is_some());
        prop_assert_eq!(files.epoll_harvest(poll, 4, readable).unwrap().len(), 0);
        // 別の口の知らせでは起きない。
        files.epoll_arrived(Stirred { outside: outside.wrapping_add(1), bits: 1 });
        prop_assert_eq!(files.epoll_harvest(poll, 4, readable).unwrap().len(), 0);
        files.epoll_arrived(Stirred { outside, bits: 1 });
        prop_assert_eq!(files.epoll_harvest(poll, 4, readable).unwrap().len(), 1);
        prop_assert_eq!(files.epoll_harvest(poll, 4, readable).unwrap().len(), usize::from(!edge));
    }
}
