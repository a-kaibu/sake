use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn a_failure_is_told_once(id in 0u64..4, server in 4u64..8, port: u16) {
        let to = Endpoint { address: [127, 0, 0, 1], port };
        let mut attempts = Attempts::new();
        prop_assert!(!attempts.tell(id));
        attempts.set(id, Attempt::Waiting { server, to });
        prop_assert_eq!(attempts.waiting_for(server), Some((id, to)));
        prop_assert_eq!(attempts.waiting_for(server.wrapping_add(4)), None);
        prop_assert!(!attempts.tell(id));
        attempts.set(id, Attempt::Refused { told: false });
        prop_assert!(attempts.tell(id));
        prop_assert!(!attempts.tell(id));
        prop_assert_eq!(attempts.of(id), Some(Attempt::Refused { told: true }));
        attempts.forget(id);
        prop_assert_eq!(attempts.of(id), None);
    }
}
