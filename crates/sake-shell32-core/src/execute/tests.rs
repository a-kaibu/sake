use proptest::prelude::*;

use super::{Command, command_line, measured_file};

proptest! {
    #[test]
    fn measured_names_are_full_paths_of_programs(drive in "[A-Za-z]", middle in "[a-z]{1,8}", extension in "\\.[eE][xX][eE]") {
        let name = format!("{drive}:\\{middle}{extension}");
        prop_assert!(measured_file(name.as_bytes()));
        prop_assert!(!measured_file(middle.as_bytes()));
    }

    #[test]
    fn command_lines_quote_the_name(file in any::<Vec<u8>>(), parameters in any::<Vec<u8>>()) {
        let line = command_line(&Command { file: &file, parameters: &parameters });
        let expected = [b"\"".as_slice(), &file, b"\" ", &parameters].concat();
        prop_assert_eq!(line, expected);
    }
}
