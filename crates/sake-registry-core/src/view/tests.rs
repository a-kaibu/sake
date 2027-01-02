use crate::class::Class;
use crate::classes::Target;
use proptest::prelude::*;

use super::*;
use crate::create::{Path, create_path};
use crate::tree::Lasting;
use crate::testing::Machine;

proptest! {
    /// HKEY_CURRENT_USER の下の開いたキーは、Software\Classes の下の違う幅の見え方だけを断り、他は同じキーからたどる。
    #[test]
    fn only_the_classes_keys_differ_by_view(classes in any::<bool>(), wide in any::<bool>(), name in "[a-c]{1,3}") {
        let mut machine = Machine::new();
        let mut keys = machine.keys();
        let user = keys.root(Root::User);
        let above = if classes { "Software\\Classes" } else { "Software\\Other" };
        let made = create_path(keys.registry, user, &units(above), (0, Lasting::Kept, &Class::default())).unwrap();
        prop_assert!(matches!(made, Path::Reached(..)));
        let from = keys.registry.child(user, &units("Software")).and_then(|software| keys.registry.child(software, &units(if classes { "Classes" } else { "Other" }))).unwrap();
        let access = AccessMask(if wide { KEY_WOW64_64KEY } else { KEY_WOW64_32KEY });
        let start = keys.view_start(Hkey(0x100), Target::Key(from), (&units(&name), access));
        let other = keys.word.is_wide() != wide;
        prop_assert_eq!(start.is_err(), classes && other);
        if let Ok(start) = start {
            prop_assert_eq!(start, Ok(Target::Key(from)));
        }
    }
}
