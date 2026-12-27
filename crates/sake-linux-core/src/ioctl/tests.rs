use proptest::prelude::*;

use super::{clone_refusal, Kinds, Pair};
use crate::errno::Errno;

proptest! {
    #[test]
    fn clones_are_refused_in_the_order_of_linux(same_mount in any::<bool>(), kinds in prop_oneof![Just(Kinds::Directory), Just(Kinds::Files), Just(Kinds::Other)], open in any::<bool>()) {
        let refused = clone_refusal(Pair { same_mount, kinds, open });
        prop_assert_eq!(refused == Errno::CrossDevice, !same_mount);
        prop_assert_eq!(refused == Errno::NotSupported, same_mount && kinds == Kinds::Files && open);
        prop_assert_eq!(refused == Errno::BadDescriptor, same_mount && kinds == Kinds::Files && !open);
        prop_assert_eq!(refused == Errno::IsDirectory, same_mount && kinds == Kinds::Directory);
    }
}
