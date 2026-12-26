use proptest::prelude::*;

use super::{ARCHIVE, Attributes, DIRECTORY, Marks, NORMAL, READONLY, SETTABLE};

proptest! {
    #[test]
    fn marks_keep_settable_bits_and_combine(bits in any::<u32>(), more in any::<u32>()) {
        let (set, other) = (Attributes::set(bits), Attributes::set(more));
        prop_assert_eq!(set.file_bits(), if bits & SETTABLE == 0 { NORMAL } else { bits & SETTABLE });
        prop_assert_eq!(set.directory_bits(), DIRECTORY | (bits & SETTABLE));
        prop_assert_eq!(set.joined(other), Attributes::set(bits | more));
        prop_assert_eq!(set.archived(), Attributes::set(bits | ARCHIVE));
        prop_assert_eq!(set.writable(), Attributes::set(bits & !READONLY));
        prop_assert_eq!(set.recreated(more), set.joined(Attributes::created(more)));
        prop_assert!(Attributes::created(more).any(ARCHIVE));
        prop_assert_eq!(Marks::file_or(Some(Marks::File(set)), other), set);
        prop_assert_eq!(Marks::file_or(Some(Marks::Directory(set)), other), other);
        prop_assert_eq!(Marks::file_or(None, other), other);
        prop_assert_eq!(Marks::File(set).is_fresh(), bits & SETTABLE == ARCHIVE);
        prop_assert_eq!(Marks::Directory(set).is_fresh(), bits & SETTABLE == 0);
    }
}
