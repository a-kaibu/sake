use proptest::prelude::*;

use super::{Reach, Verb, command_line, program_of, shown, verb_of};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

proptest! {
    #[test]
    fn verbs_are_read_in_any_case(open in "[oO][pP][eE][nN]", runas in "[rR][uU][nN][aA][sS]", other in "z[a-z]{0,8}", handled in "[pP][rR][oO][pP][eE][rR][tT][iI][eE][sS]") {
        prop_assert_eq!(verb_of(Some(&units(&open))), Some(Verb::Default));
        prop_assert_eq!(verb_of(None), Some(Verb::Default));
        prop_assert_eq!(verb_of(Some(&[])), Some(Verb::Default));
        prop_assert_eq!(verb_of(Some(&units(&runas))), Some(Verb::RunAs));
        prop_assert_eq!(verb_of(Some(&units(&other))), Some(Verb::Unregistered));
        prop_assert_eq!(verb_of(Some(&units(&handled))), None);
    }

    #[test]
    fn names_are_read_by_their_shape(stem in "[a-z]{1,8}", dir in "[a-z]{1,8}", quoted in any::<bool>()) {
        let wrap = |name: String| units(&if quoted { format!("\"{name}\"") } else { name });
        let bare = program_of(&wrap(stem.clone())).unwrap();
        prop_assert_eq!(bare.name, units(&format!("{stem}.exe")));
        prop_assert_eq!(bare.extensionless, Some(units(&stem)));
        prop_assert_eq!(bare.reach, Reach::Bare);
        let relative = program_of(&wrap(format!("{dir}\\{stem}.EXE"))).unwrap();
        prop_assert!(relative.executable);
        prop_assert_eq!(relative.reach, Reach::Relative);
        let full = program_of(&wrap(format!("C:\\{dir}\\{stem}.txt"))).unwrap();
        prop_assert!(!full.executable);
        prop_assert_eq!(full.reach, Reach::Full);
        for refused in [format!("http://{stem}"), format!("C:{stem}.exe"), format!("\\{stem}.exe"), format!("{stem}."), String::new()] {
            let refused = units(&refused);
            prop_assert_eq!(program_of(&refused), None);
        }
    }

    #[test]
    fn the_low_half_of_the_show_value_reaches_the_child(low in any::<u16>(), high in any::<u16>()) {
        prop_assert_eq!(shown(u32::from(high) << 16 | u32::from(low)), low);
    }

    #[test]
    fn command_lines_quote_the_full_name(dir in "[a-z]{1,8}", name in "[a-z]{1,8}\\.exe", parameters in "[ -~]{0,8}") {
        let line = command_line(&[&dir, &name], &units(&parameters));
        prop_assert_eq!(line, units(&format!("\"C:\\{dir}\\{name}\" {parameters}")));
    }
}
