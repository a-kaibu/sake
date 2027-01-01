use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::{Launching, executable, information, launching};
use crate::plist::Value;

proptest! {
    #[test]
    fn the_information_list_is_beside_the_executable(root in "(/[a-z]{1,6}){0,3}", program in "[a-z]{1,6}", bundled in any::<bool>()) {
        let path = if bundled { format!("{root}/A.app/Contents/MacOS/{program}") } else { format!("{root}/MacOS/{program}") };
        let expected = bundled.then(|| format!("{root}/A.app/Contents/Info.plist").into_bytes());
        prop_assert_eq!(information(path.as_bytes()), expected);
    }

    #[test]
    fn the_keys_of_the_list_are_read(principal in proptest::option::of("[A-Za-z]{0,8}"), nib in proptest::option::of("[A-Za-z]{0,8}"), storyboard in any::<bool>(), other in any::<i64>()) {
        let mut held = BTreeMap::new();
        held.insert("CFBundleVersion".to_owned(), Value::Integer(other));
        if let Some(principal) = &principal {
            held.insert("NSPrincipalClass".to_owned(), Value::String(principal.clone()));
        }
        if let Some(nib) = &nib {
            held.insert("NSMainNibFile".to_owned(), Value::String(nib.clone()));
        }
        if storyboard {
            held.insert("NSMainStoryboardFile".to_owned(), Value::String("Main".to_owned()));
        }
        prop_assert_eq!(launching(&Value::Dictionary(held)), Some(Launching { principal, nib, storyboard }));
        prop_assert_eq!(launching(&Value::Integer(other)), None);
    }

    #[test]
    fn the_executable_is_one_name(name in "[A-Za-z./]{0,4}") {
        let mut held = BTreeMap::new();
        held.insert("CFBundleExecutable".to_owned(), Value::String(name.clone()));
        let one = !name.is_empty() && name != "." && name != ".." && !name.contains('/');
        let list = Value::Dictionary(held);
        prop_assert_eq!(executable(&list), one.then_some(name.as_str()));
        let text = Value::String(name.clone());
        prop_assert_eq!(executable(&text), None);
    }
}
