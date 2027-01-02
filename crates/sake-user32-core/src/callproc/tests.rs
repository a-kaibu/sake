use proptest::prelude::*;

use super::ansi_target;
use crate::cases::User32Case;

proptest! {
    #[test]
    fn only_a_narrow_procedure_is_called(proc in prop_oneof![Just(0_u32), 1_u32..], wide_class in any::<bool>()) {
        let expected = if proc == 0 { Err(User32Case::NullWindowProc) } else if wide_class { Err(User32Case::WideClass) } else { Ok(proc) };
        prop_assert_eq!(ansi_target(proc, wide_class), expected);
    }
}
