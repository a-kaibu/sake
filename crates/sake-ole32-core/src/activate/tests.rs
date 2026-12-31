use proptest::prelude::*;
use sake_winapi::portable::WordOut;
use sake_winapi::args::ValueType;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation};

use super::class::Class;
use super::{Aggregation, CoCreateInstance};
use crate::registry::world::{CLSID, IID, OBJECTS, OUT, World};

proptest! {
    /// 葉の DLL のクラスは、求める口があれば参照 1 の物を渡し、無ければ NULL。集約はクラスの定めの通りに扱う。
    #[test]
    fn a_leaf_class_is_made_by_its_maker(id in any::<[u8; 16]>(), offered in any::<bool>(), outer in any::<bool>(), kind in 0_usize..3) {
        prop_assume!(Class::of(&id).is_none());
        let aggregation = [Aggregation::Refused, Aggregation::Ignored, Aggregation::Unmeasured][kind];
        let mut world = World::new();
        world.leaf.0 = Some((id, aggregation));
        world.put(CLSID, &id);
        world.put(IID, &[u8::from(!offered); 16]);
        world.put(OUT, &[0xCC; 4]);
        let args = (CLSID, Va::new(if outer { OBJECTS[0] } else { 0 }), ValueType(1), IID, WordOut::narrow(OUT));
        if outer && aggregation == Aggregation::Unmeasured {
            prop_assert!(matches!(CoCreateInstance::start(world.state(), args), Err(Halt::Refused(_))));
            return Ok(());
        }
        let answer = world.run::<CoCreateInstance>(args, World::errand);
        let (value, given) = if outer && aggregation == Aggregation::Refused {
            (0x8004_0110, 0)
        } else if offered {
            (0, OBJECTS[3])
        } else {
            (0x8000_4002, 0)
        };
        prop_assert_eq!((answer.value, world.error), (value, Some(0x36B7)));
        prop_assert_eq!(world.word(OUT), given);
        prop_assert_eq!(world.held(), if given == 0 { Vec::new() } else { vec![(given, 1)] });
    }

    /// どの作り手も無く、登録したこともないクラスは、「登録が無い」と答えずに止まる。
    #[test]
    fn an_unknown_class_is_not_denied(id in any::<[u8; 16]>()) {
        prop_assume!(Class::of(&id).is_none());
        let mut world = World::new();
        world.put(CLSID, &id);
        let started = CoCreateInstance::start(world.state(), (CLSID, Va::new(0), ValueType(1), IID, WordOut::narrow(OUT)));
        prop_assert!(matches!(started, Err(Halt::Refused(_))));
    }
}
