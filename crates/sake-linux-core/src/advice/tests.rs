use proptest::prelude::*;

use super::{advised, copied, Span};
use crate::errno::Errno;

proptest! {
    #[test]
    fn only_the_known_advices_are_taken(length in prop_oneof![-4_i64..4, any::<i64>()], advice in 0_u32..10) {
        prop_assert_eq!(advised(length, advice), if length >= 0 && advice <= 5 { Ok(()) } else { Err(Errno::Invalid) });
    }

    #[test]
    fn copies_stop_at_the_end_and_never_overlap(from in 0_i64..64, to in 0_i64..64, length in 0_u64..64, size in 0_u64..64, same in any::<bool>()) {
        let wanted = length.min(size.saturating_sub(from.unsigned_abs()));
        let overlapping = (0..wanted).any(|at| (0..wanted).any(|other| from.unsigned_abs().saturating_add(at) == to.unsigned_abs().saturating_add(other)));
        let answer = if same && overlapping { Err(Errno::Invalid) } else { Ok(wanted) };
        prop_assert_eq!(copied(Span { from, to, length }, size, same), answer);
    }

    #[test]
    fn impossible_places_are_refused(from in prop_oneof![Just(-1_i64), Just(-100), Just(i64::MAX), Just(0)], length in 1_u64..4) {
        let wanted = match from {
            // (-1 に 1 以上を足すと、符号なしでは一周する)
            -1 => Err(Errno::Overflow),
            -100 => Err(Errno::Invalid),
            _ => Ok(length.min(10)),
        };
        // (終わりより後の位置は、写す長さが 0 になるので通る)
        let wanted = if from == i64::MAX { Ok(0) } else { wanted };
        prop_assert_eq!(copied(Span { from, to: 0, length }, 10, false), wanted);
    }
}
