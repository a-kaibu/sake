use proptest::prelude::*;

use crate::table::Status;
use crate::tests::files;
use crate::{Failure, Family, Process, Reception, Refusal, RouteKind};

const READ: Reception = Reception { keep: false, dontwait: true };

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn answers_are_read_in_order(first in prop::collection::vec(any::<u8>(), 1..40), second in prop::collection::vec(any::<u8>(), 1..40), room in 0usize..50, raw: bool) {
        let kind = if raw { RouteKind::Raw } else { RouteKind::Datagram };
        let mut files = files();
        let fd = files.route_socket(kind, Status::NONBLOCK, false).unwrap();
        prop_assert!(files.routing(fd));
        prop_assert_eq!(files.socket_facts(fd).map(|facts| facts.family), Ok(Family::Route(kind)));
        files.route_answer(fd, first.clone()).unwrap();
        files.route_answer(fd, second.clone()).unwrap();
        let mut out = vec![0; room];
        let kept = files.route_receive(fd, &mut out, Reception { keep: true, dontwait: true });
        prop_assert_eq!(kept, Ok((room.min(first.len()), first.len())));
        prop_assert_eq!(files.route_receive(fd, &mut out, READ), kept);
        prop_assert_eq!(files.route_receive(fd, &mut out, READ), Ok((room.min(second.len()), second.len())));
        prop_assert_eq!(files.route_receive(fd, &mut out, READ), Err(Failure::Refused(Refusal::WouldBlock)));
        prop_assert_eq!(files.close(fd), Ok(()));
    }

    #[test]
    fn numbers_are_not_shared(process in 1u32..100_000) {
        let mut files = files();
        let one = files.route_socket(RouteKind::Raw, Status::NONE, false).unwrap();
        let two = files.route_socket(RouteKind::Raw, Status::NONE, false).unwrap();
        prop_assert_eq!(files.route_name(one), Ok(0));
        prop_assert_eq!(files.route_bind(one, 0, Process(process)), Ok(()));
        prop_assert_eq!(files.route_name(one), Ok(process));
        prop_assert_eq!(files.route_bind(one, process.wrapping_add(1), Process(process)), Err(Failure::Refused(Refusal::Invalid)));
        prop_assert_eq!(files.route_bind(two, process, Process(process)), Err(Failure::Refused(Refusal::AddressInUse)));
        prop_assert_eq!(files.route_bind(two, 0, Process(process)), Ok(()));
        prop_assert!(files.route_name(two).is_ok_and(|port| port != process && port != 0));
    }
}
