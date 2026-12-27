use proptest::prelude::*;

use super::{Counter, Counting, MOST};
use crate::Refusal;

proptest! {
    #[test]
    fn what_is_added_is_taken_out(initial in any::<u32>(), added in prop::collection::vec(any::<u64>(), 0..8), one in any::<bool>()) {
        let counting = if one { Counting::One } else { Counting::Whole };
        let mut counter = Counter::new(u64::from(initial), counting);
        let mut held = u128::from(initial);
        for value in added {
            let fits = value <= MOST && held.saturating_add(u128::from(value)) <= u128::from(MOST);
            let refused = if value > MOST { Err(Refusal::Invalid) } else { Err(Refusal::WouldBlock) };
            prop_assert_eq!(counter.add(value), if fits { Ok(()) } else { refused });
            if fits {
                held = held.saturating_add(u128::from(value));
            }
            prop_assert_eq!(counter.ready().write, held < u128::from(MOST));
        }
        prop_assert_eq!(counter.ready().read, held > 0);
        match counter.take() {
            Ok(taken) => prop_assert_eq!(u128::from(taken), if one { 1 } else { held }),
            Err(refusal) => prop_assert_eq!((refusal, held), (Refusal::WouldBlock, 0)),
        }
    }
}
