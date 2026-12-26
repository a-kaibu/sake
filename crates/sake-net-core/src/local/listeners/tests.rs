use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn connections_are_taken_in_order(ends in prop::collection::vec(any::<u64>(), 0..8)) {
        let mut listeners = Listeners::new();
        listeners.listen(1, 8);
        for end in &ends {
            prop_assert_eq!(listeners.push(Arrival { server: 1, end: *end }), Ok(()));
            prop_assert!(listeners.waiting(*end));
        }
        prop_assert_eq!(listeners.has_pending(1), !ends.is_empty());
        for end in &ends {
            prop_assert_eq!(listeners.pop(1), Ok(Some(*end)));
        }
        prop_assert_eq!(listeners.pop(1), Ok(None));
    }

    #[test]
    fn a_queue_takes_one_more_than_its_backlog(backlog in 0u32..8) {
        let mut listeners = Listeners::new();
        listeners.listen(1, backlog);
        let mut taken = 0u64;
        while listeners.full(1) == Ok(false) {
            prop_assert_eq!(listeners.push(Arrival { server: 1, end: taken }), Ok(()));
            taken = taken.saturating_add(1);
        }
        prop_assert_eq!(taken, u64::from(backlog).saturating_add(1));
        listeners.listen(1, backlog.saturating_add(1));
        prop_assert_eq!(listeners.full(1), Ok(false));
        prop_assert_eq!(listeners.close(1).len(), usize::try_from(taken).unwrap_or_default());
        prop_assert!(!listeners.listening(1));
    }

    #[test]
    fn the_queue_length_follows_pushes_and_pops(pushed in 0usize..9, popped in 0usize..12) {
        let mut listeners = Listeners::new();
        listeners.listen(1, 8);
        for end in 0u64..9 {
            if usize::try_from(end).is_ok_and(|end| end < pushed) {
                prop_assert_eq!(listeners.push(Arrival { server: 1, end }), Ok(()));
            }
        }
        for _ in 0..popped {
            prop_assert!(listeners.pop(1).is_ok());
        }
        let left = pushed.saturating_sub(popped);
        prop_assert_eq!(listeners.queued(1), left);
        prop_assert_eq!(listeners.has_pending(1), left != 0);
        prop_assert_eq!(listeners.queued(2), 0);
    }
}
