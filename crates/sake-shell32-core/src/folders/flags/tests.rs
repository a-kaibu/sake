use proptest::prelude::*;

use super::{Asked, CREATE, known_asked, location_creates, path_creates};

proptest! {
    #[test]
    fn prop_dont_verify_cancels_create(flags in any::<u32>()) {
        let checked = path_creates(flags);
        if flags & !(0xDF00) != 0 {
            prop_assert_eq!(checked, None);
        }
        if let Some(creates) = checked {
            prop_assert_eq!(creates, flags & CREATE != 0 && flags & 0x4000 == 0);
        }
        prop_assert_eq!(location_creates(flags), if flags & 0x1000 == 0 { checked } else { None });
    }

    #[test]
    fn prop_a_known_folder_flag_has_one_meaning(quiet in prop::sample::select(vec![0u32, 1, 0x100, 0x1000, 0x2000, 0x4000, 0x1_0000, 0x10_0000])) {
        prop_assert_eq!(known_asked(quiet), Some(Asked::Current));
        prop_assert_eq!(known_asked(quiet | CREATE), Some(Asked::Create));
        prop_assert_eq!(known_asked(quiet | 0x400), Some(Asked::Default));
        prop_assert_eq!(known_asked(quiet | 0x200), None);
        prop_assert_eq!(known_asked(quiet | 0x800), None);
        prop_assert_eq!(known_asked(quiet | 0x8000_0000), None);
    }
}
