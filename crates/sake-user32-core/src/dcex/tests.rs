use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn a_cached_dc_follows_its_flags(flags in 0_u32..0x200) {
        match read(flags) {
            Read::Cached(wanted) => {
                prop_assert_ne!(flags & CACHE, 0);
                prop_assert_eq!(wanted.window, flags & WINDOW != 0);
                prop_assert_eq!(wanted.children, flags & CHILDREN != 0);
                prop_assert_eq!(wanted.siblings, flags & SIBLINGS != 0);
                prop_assert_eq!(wanted.parent, flags & PARENT != 0);
            }
            Read::Uncached => prop_assert_eq!(flags & CACHE, 0),
            Read::Unmeasured => prop_assert!(flags & !KNOWN != 0 || flags & 0xC0 == 0xC0),
        }
    }
}
