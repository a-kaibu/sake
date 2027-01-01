use super::{FOLDER, HAS_SUBFOLDER, directory, file, is_folder, root};
use proptest::prelude::*;

proptest! {
    #[test]
    fn prop_folders_are_those_with_the_folder_bit(name in "[a-z]{1,6}(\\.(zip|lnk|txt|7z|library-ms))?") {
        prop_assert_eq!(is_folder(name.as_bytes(), false), file(name.as_bytes(), 0) & FOLDER != 0);
        prop_assert!(is_folder(name.as_bytes(), true));
    }

    #[test]
    fn prop_file_attributes_add_their_own_bits(attributes in 0_u32..0x100) {
        let plain = file(b"a.txt", 0);
        let asked = file(b"A.TXT", attributes);
        let added = asked & !plain;
        prop_assert_eq!(asked & plain, plain);
        prop_assert_eq!(added & 0x4_0000 != 0, attributes & 1 != 0);
        prop_assert_eq!(added & 0x18_8000 != 0, attributes & 2 != 0);
        prop_assert_eq!(added & 0x1000 != 0, attributes & 4 != 0);
    }

    #[test]
    fn prop_directories_only_show_hidden_and_subfolders(attributes in 0_u32..0x100, has in any::<bool>()) {
        let asked = directory(attributes, has);
        prop_assert_eq!(asked, directory(attributes & 2, has));
        prop_assert_eq!(asked & HAS_SUBFOLDER != 0, has);
        prop_assert_eq!(directory(0, has) & !0x22, root(has));
    }
}
