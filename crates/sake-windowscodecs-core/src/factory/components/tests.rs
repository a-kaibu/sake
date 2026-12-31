//! 部品の情報と工場を作る方法の性質。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;

use super::*;
use crate::object::Face;
use crate::testing::word;

/// 工場と、GUID の置き場と、出力先。
const THIS: u32 = 0x1000;
const CLSID: u32 = 0x3000;
const OUT: u32 = 0x4000;

fn component(guid: [u8; 16]) -> Component {
    match guid.first() {
        Some(1) => Component::Format,
        Some(2) => Component::Other,
        _ => Component::Unregistered,
    }
}

fn memory(first: u8) -> BTreeMap<u32, u8> {
    let guid = (CLSID..CLSID + 16).map(|at| (at, first));
    guid.chain((OUT..OUT + 4).map(|at| (at, 0xcc))).collect()
}

/// 工場を作る方法の借りる状態。
fn greeting<'a>(greeted: &'a mut bool, memory: &'a mut BTreeMap<u32, u8>) -> Greeting<'a> {
    Greeting { greeted, guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
}

proptest! {
    #[test]
    fn a_format_has_one_info(first in 1u8..4, address in 0x5000u32..0x6000) {
        let mut objects = Objects::default();
        objects.insert(Face::Factory, THIS, Object::Factory);
        let mut infos = BTreeMap::new();
        let mut listed = Listed::Nothing;
        let mut memory = memory(first);
        macro_rules! state {
            () => {
                State { objects: &mut objects, infos: &mut infos, listed: &mut listed, component, guest: greeting(&mut false, &mut memory).guest }
            };
        }
        let args = (ComObject(THIS), Va::new(CLSID), sake_winapi::portable::WordOut::narrow(Va::new(OUT)));
        let started = CreateComponentInfo::start(state!(), args);
        match started {
            Ok(Step::Ask(NewWicObject(Object::Info(guid)), next)) => {
                prop_assert_eq!((first, guid), (1, [1; 16]));
                state!().objects.insert(Face::Info, address, Object::Info(guid));
                let made = CreateComponentInfo::resume(state!(), next, address);
                prop_assert!(made.is_ok());
                prop_assert_eq!(word(&memory, OUT), address);
                let again = CreateComponentInfo::start(state!(), args);
                let done = matches!(again, Ok(Step::Done(Answer { value: 0, .. })));
                prop_assert!(done);
                prop_assert_eq!(objects.add_ref::<Halt>(address, foreign()), Ok(4));
            }
            Ok(Step::Done(Answer { value, .. })) => {
                prop_assert_eq!((first, value), (3, 0x8898_2f50));
                prop_assert_eq!(listed, Listed::Everything);
            }
            Ok(Step::Ask(..)) | Err(_) => prop_assert_eq!(first, 2),
        }
    }

    #[test]
    fn only_the_two_versions_make_a_factory(version in 0x234u32..0x23a) {
        let mut greeted = false;
        let mut memory = memory(0);
        let started = CreateImagingFactory::start(greeting(&mut greeted, &mut memory), (Revision(version), sake_winapi::portable::WordOut::narrow(Va::new(OUT))));
        let asked = matches!(started, Ok(Step::Ask(NewWicObject(Object::Factory), _)));
        prop_assert_eq!(asked, VERSIONS.contains(&version));
        prop_assert_eq!(greeted, asked);
    }
}
