//! 持ち主の取り出しの性質の試験。

use std::rc::Rc;

use super::*;
use crate::object::unknown::{GetClassLinkage, GetOwner, GetParent};
use crate::watches::Watches;

proptest! {
    #[test]
    fn a_factory_has_no_parent(name in any::<[u8; 16]>()) {
        let mut objects = table(Kind::Factory { first: false, watches: Watches::default() });
        let mut farewells = Vec::new();
        let mut memory = named(name);
        let asked = GetParent::start(view(&mut objects, &mut farewells, &mut memory), (ComObject(THIS), Va::new(NAME), Va::new(OUT)));
        let refused = matches!(asked, Ok(Step::Done(Answer { value: 0x8000_4002, .. })));
        prop_assert!(refused);
        prop_assert_eq!(words(&memory), vec![0]);
    }

    #[test]
    fn a_child_answers_with_its_device(misc in any::<u32>()) {
        let (mut objects, id) = buffer_table(misc);
        let mut farewells = Vec::new();
        let mut memory = named(UNKNOWN);
        let device = objects.above(id, |kind| matches!(kind, Kind::Device(_))).expect("装置");
        for start in [GetOwner::start, GetParent::start] {
            let asked = start(view(&mut objects, &mut farewells, &mut memory), (ComObject(THIS), Va::new(NAME), Va::new(OUT)));
            let handed = matches!(asked, Ok(Step::Ask(Making { which: Which::Known(found), .. }, _)) if found == device);
            prop_assert!(handed);
        }
    }

    #[test]
    fn only_an_instance_has_a_linkage(_seed in any::<u8>()) {
        let mut objects = table(Kind::Child(Child::Layout(Rc::new(Vec::new()))));
        let mut farewells = Vec::new();
        let mut memory = memory(0);
        let asked = GetClassLinkage::start(view(&mut objects, &mut farewells, &mut memory), (ComObject(THIS), Va::new(OUT)));
        prop_assert!(asked.is_err());
    }
}
