//! 工場の方法の性質の試験。

use proptest::prelude::*;
use sake_winapi::args::{Capacity, ComObject, Handle};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Operation, Step};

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

/// IID_IDXGIFactory1。
const FACTORY1: [u8; 16] = sake_num::guid(0x770aae78_f26f_4dba_a829_253c83d1b387);

proptest! {
    #[test]
    fn only_the_first_factory_answers_the_first(first in any::<bool>()) {
        let objects = a_factory();
        let mut memory = memory(0);
        memory.extend((0x2000u32..).zip(FACTORY1));
        let marked = Founding::Marked { first, iid: 0x2000, out: OUT };
        let step = CreateDxgiFactory::resume(described(&objects, &mut memory), marked, 0);
        prop_assert_eq!(matches!(step, Ok(Step::Ask(Marking::Show(_), _))), first);
    }
}

proptest! {
    #[test]
    fn only_tearing_is_a_feature(feature in 0u32..3, size in 0u32..9) {
        let objects = a_factory();
        let mut memory = memory(0);
        prop_assert_eq!(creation_flags(described(&objects, &mut memory), (ComObject(THIS),)), Ok(Answer::new(0)));
        let args = (ComObject(THIS), Feature(feature), Va::new(OUT), Capacity(size));
        let answer = check_feature_support(described(&objects, &mut memory), args);
        let known = feature == 0 && size == 4;
        prop_assert_eq!(answer, Ok(Answer::new(if known { 0 } else { 0x887A_0001 })));
        prop_assert_eq!(words(&memory), if known { vec![1] } else { Vec::new() });
    }
}
