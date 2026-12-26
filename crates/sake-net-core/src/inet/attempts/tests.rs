use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn a_failure_is_told_once(id in 0u64..4, server in 4u64..8, port: u16) {
        let to = Endpoint { address: [127, 0, 0, 1], port };
        let mut attempts = Attempts::new();
        prop_assert_eq!(attempts.tell(id), None);
        attempts.set(id, Attempt::Waiting { server, to });
        prop_assert_eq!(attempts.waiting_for(server), Some((id, to)));
        prop_assert_eq!(attempts.waiting_for(server.wrapping_add(4)), None);
        prop_assert_eq!(attempts.tell(id), None);
        attempts.set(id, Attempt::Failed { why: Unreached::Refused, told: false });
        prop_assert_eq!(attempts.tell(id), Some(Unreached::Refused));
        prop_assert_eq!(attempts.tell(id), None);
        prop_assert_eq!(attempts.of(id), Some(Attempt::Failed { why: Unreached::Refused, told: true }));
        attempts.forget(id);
        prop_assert_eq!(attempts.of(id), None);
    }

    #[test]
    fn a_dial_is_asked_once(ids in prop::collection::btree_set(any::<u64>(), 0..8), port: u16) {
        let to = Endpoint { address: [10, 0, 0, 1], port };
        let mut attempts = Attempts::new();
        for &id in &ids {
            attempts.set(id, Attempt::Dialing { to, asked: false });
        }
        prop_assert_eq!(attempts.dialing(), !ids.is_empty());
        prop_assert_eq!(attempts.ask(), ids.iter().map(|&id| (id, to)).collect::<Vec<_>>());
        prop_assert_eq!(attempts.ask(), vec![]);
        prop_assert_eq!(attempts.dialing(), !ids.is_empty());
    }
}
