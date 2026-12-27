//! IUnknown の性質。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Operation, Step};

use super::{QueryInterface, State, add_ref};
use crate::object::{Face, Object};
use crate::source::Objects;
use crate::testing::word;

/// 物と、IID の置き場と、出力先。
const THIS: u32 = 0x1000;
const IID: u32 = 0x3000;
const OUT: u32 = 0x4000;

/// IID_IWICImagingFactory。
const FACTORY: [u8; 16] = sake_num::guid(0xEC5EC8A9_C395_4314_9C77_54D7A935FF70);

fn memory() -> BTreeMap<u32, u8> {
    let mut memory = BTreeMap::new();
    for (at, byte) in (IID..).zip(FACTORY) {
        memory.insert(at, byte);
    }
    for at in OUT..OUT + 4 {
        memory.insert(at, 0xcc);
    }
    memory
}

fn state<'a>(objects: &'a mut Objects, memory: &'a mut BTreeMap<u32, u8>) -> State<'a> {
    let guest = Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
    State { objects, guest }
}

fn factory() -> Objects {
    let mut objects = Objects::default();
    objects.insert(Face::Factory, THIS, Object::Factory);
    objects
}

proptest! {
    #[test]
    fn references_count_up(times in 1u32..20) {
        let mut objects = factory();
        let mut memory = memory();
        for count in 1..=times {
            let answered = add_ref(state(&mut objects, &mut memory), (ComObject(THIS),)).map(|answer| answer.value);
            prop_assert_eq!(answered, Ok(count.saturating_add(1)));
        }
    }

    #[test]
    fn a_known_face_is_handed_out_again(null in any::<bool>()) {
        let mut objects = factory();
        let mut memory = memory();
        let out = if null { 0 } else { OUT };
        let step = QueryInterface::start(state(&mut objects, &mut memory), (ComObject(THIS), Va::new(IID), Va::new(out)));
        let answered = match step {
            Ok(Step::Done(Answer { value, .. })) => Some(value),
            Ok(Step::Ask(..)) | Err(_) => None,
        };
        prop_assert_eq!(answered, Some(if null { 0x8007_0057 } else { 0 }));
        prop_assert_eq!(word(&memory, OUT), if null { 0xcccc_cccc } else { THIS });
    }
}
