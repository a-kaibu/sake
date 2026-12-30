use proptest::prelude::*;

use super::{Errand, Op};

proptest! {
    #[test]
    fn a_failure_keeps_only_the_cleanup(object: u32, array: u32, out: u32, code in 0x8000_0000..u32::MAX) {
        let mut work = Errand::new();
        work.next(&[Op::Keep(object), Op::Unlock(array), Op::Made { array, out }]);
        work.fail(code);
        prop_assert_eq!(work.answer, code);
        prop_assert_eq!(work.ops, vec![Op::Discard { array, out }, Op::Unlock(array)]);
    }
}
