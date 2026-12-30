//! 工場の方法の性質の試験。

use proptest::prelude::*;
use sake_winapi::args::{ComObject, Handle};
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;

use super::*;
use crate::object::testing::{OUT, THIS, memory, table, words, described};
use crate::watches::Watches;

fn a_factory() -> Objects<Kind> {
    table(Kind::Factory { first: false, watches: Watches::default() })
}

proptest! {
    #[test]
    fn a_factory_stays_current(_seed in any::<u8>()) {
        let objects = a_factory();
        let mut memory = memory(0);
        prop_assert_eq!(is_current(described(&objects, &mut memory), (ComObject(THIS),)), Ok(Answer::new(1)));
        prop_assert_eq!(is_windowed_stereo_enabled(described(&objects, &mut memory), (ComObject(THIS),)), Ok(Answer::new(0)));
        prop_assert_eq!(get_window_association(described(&objects, &mut memory), (ComObject(THIS), Va::new(OUT))), Ok(Answer::new(0)));
        prop_assert_eq!(words(&memory), vec![0]);
    }

    #[test]
    fn a_software_adapter_is_not_made(module in any::<u32>()) {
        let objects = a_factory();
        let mut memory = memory(0);
        let made = create_software_adapter(described(&objects, &mut memory), (ComObject(THIS), Handle(module), Va::new(OUT)));
        prop_assert_eq!(made.is_ok(), module == 0);
    }

    #[test]
    fn a_shared_luid_needs_a_handle(resource in any::<u32>(), out in any::<u32>()) {
        let objects = a_factory();
        let mut memory = memory(0);
        let asked = shared_resource_adapter_luid(described(&objects, &mut memory), (ComObject(THIS), Handle(resource), Va::new(out)));
        let wanted = if resource == 0 || out == 0 { 0x887A_0001 } else { 0x8876_0873 };
        prop_assert_eq!(asked, Ok(Answer::new(wanted)));
    }
}
