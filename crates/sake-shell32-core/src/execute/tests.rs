use proptest::prelude::*;

use super::{Reach, Verb, command_line, program_of, shown, verb_of};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

proptest! {
    #[test]
    fn open_in_any_case_is_the_default_verb(verb in "[oO][pP][eE][nN]", other in "[a-z]{5,8}") {
        prop_assert_eq!(verb_of(Some(&units(&verb))), Some(Verb::Default));
        prop_assert_eq!(verb_of(None), Some(Verb::Default));
        let other = units(&other);
        prop_assert_eq!(verb_of(Some(&other)), None);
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
    fn measured_show_values_pass_through(show in any::<u32>()) {
        let measured = [0, 1, 3, 4, 10].contains(&show);
        prop_assert_eq!(shown(show).map(u32::from), measured.then_some(show));
    }

    #[test]
    fn command_lines_quote_the_full_name(dir in "[a-z]{1,8}", name in "[a-z]{1,8}\\.exe", parameters in "[ -~]{0,8}") {
        let line = command_line(&[&dir, &name], &units(&parameters));
        prop_assert_eq!(line, units(&format!("\"C:\\{dir}\\{name}\" {parameters}")));
    }
}
