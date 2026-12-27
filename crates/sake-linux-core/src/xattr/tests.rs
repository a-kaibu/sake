use proptest::prelude::*;

use super::{conditions, named, value_length, written, Conditions, NAME_MOST};
use crate::errno::Errno;

proptest! {
    #[test]
    fn only_the_two_flags_are_known(flags in 0_u32..16) {
        let wanted = if flags < 4 { Ok(Conditions { create: flags & 1 != 0, replace: flags & 2 != 0 }) } else { Err(Errno::Invalid) };
        prop_assert_eq!(conditions(flags), wanted);
    }

    #[test]
    fn names_have_a_length(length in 0_usize..300) {
        let name = vec![b'a'; length];
        let wanted = if length == 0 || length > NAME_MOST { Err(Errno::Range) } else { Ok(name.clone()) };
        prop_assert_eq!(named(Some(name)), wanted);
        prop_assert_eq!(named(None), Err(Errno::Range));
    }

    #[test]
    fn values_have_a_length(size in prop_oneof![65_530_u32..65_545, any::<u32>()]) {
        prop_assert_eq!(value_length(size), if size <= 65_536 { Ok(size) } else { Err(Errno::ArgumentsTooLong) });
    }

    #[test]
    fn an_empty_room_only_asks_the_length(length in 0_usize..100, room in 0_u32..100) {
        let wanted = if room == 0 { Ok(false) } else if usize::try_from(room).unwrap() < length { Err(Errno::Range) } else { Ok(true) };
        prop_assert_eq!(written(length, room), wanted);
    }
}
