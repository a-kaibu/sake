//! IUnknown と付けるデータの性質の試験。

use proptest::prelude::*;
use sake_num::guid;
use sake_ordered::BTreeMap;
use sake_raster::shading::contents::Contents;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Operation, Step};

use super::super::Kind;
use super::super::child::Child;
use super::super::lookup::object_of;
use super::super::parts::Memory;
use super::super::shaping::keyed;
use super::super::making::{Making, Which};
use super::super::testing::{OUT, ROOM, THIS, a_device, memory, table, words};
use super::*;
use crate::describe::buffer;
use crate::faces::Face;
use crate::lives::Id;
use crate::resource::MISC_KEYED;

mod owners;

/// GUID の番地。
const NAME: u32 = 0x7000;

/// IID_IUnknown。
const UNKNOWN: [u8; 16] = guid(0x00000000_0000_0000_C000_000000000046);

/// IID_IDXGIKeyedMutex。
const KEYED_MUTEX: [u8; 16] = guid(0x9D8E1289_D7B3_465F_8126_250E349AF85D);

/// その他の旗が `misc` のバッファを面 [`THIS`] に持つ表。
fn buffer_table(misc: u32) -> (Objects<Kind>, Id) {
    let mut described = buffer([256, 0, 0, 0, 0, 0]).expect("バッファ");
    described.misc = misc;
    let resource = described.holding(Memory::Host(Contents::default()));
    let mut objects = Objects::default();
    let device = objects.place(a_device(), Vec::new(), Vec::new()).expect("装置");
    let id = objects.place(Kind::Child(Child::Resource(Box::new(resource))), vec![device], Vec::new()).expect("資源");
    objects.show(id, Face::Main, THIS).expect("面");
    (objects, id)
}

/// GUID を [`NAME`] に、4096 の語を [`ROOM`] に持つメモリ。
fn named(guid: [u8; 16]) -> BTreeMap<u32, u8> {
    let mut memory = memory(4096);
    for (at, byte) in (NAME..).zip(guid) {
        memory.insert(at, byte);
    }
    memory
}

pub(super) fn view<'a>(objects: &'a mut Objects<Kind>, farewells: &'a mut Vec<u32>, memory: &'a mut BTreeMap<u32, u8>) -> Unknown<'a> {
    Unknown { objects, farewells, guest: Guest::sole(memory) }
}

proptest! {
    #[test]
    fn a_query_answers_with_a_face_or_null(other in any::<[u8; 16]>()) {
        let mut objects = table(a_device());
        let mut farewells = Vec::new();
        let mut known = named(UNKNOWN);
        let asked = QueryInterface::start(view(&mut objects, &mut farewells, &mut known), (ComObject(THIS), Va::new(NAME), Va::new(OUT)));
        let handed = matches!(asked, Ok(Step::Ask(Making { which: Which::Known(_), then: None, .. }, _)));
        prop_assert!(handed);
        prop_assume!(other != UNKNOWN && iid_is_not_named(other));
        let mut unknown = named(other);
        let asked = QueryInterface::start(view(&mut objects, &mut farewells, &mut unknown), (ComObject(THIS), Va::new(NAME), Va::new(OUT)));
        let refused = matches!(asked, Ok(Step::Done(Answer { value: 0x8000_4002, .. })));
        prop_assert!(refused);
        prop_assert_eq!(words(&unknown), vec![0]);
    }

    #[test]
    fn only_a_keyed_resource_answers_the_keyed_mutex(misc in any::<u32>()) {
        let (mut objects, id) = buffer_table(misc);
        let wanted = misc & MISC_KEYED != 0;
        prop_assert_eq!(keyed(&objects, id), wanted);
        prop_assert!(object_of(&objects, id).is_ok());
        let mut farewells = Vec::new();
        let mut memory = named(KEYED_MUTEX);
        let asked = QueryInterface::start(view(&mut objects, &mut farewells, &mut memory), (ComObject(THIS), Va::new(NAME), Va::new(OUT)));
        let handed = matches!(asked, Ok(Step::Ask(Making { face: Face::KeyedMutex, .. }, _)));
        let refused = matches!(asked, Ok(Step::Done(Answer { value: 0x8000_4002, .. })));
        prop_assert_eq!((handed, refused), (wanted, !wanted));
    }

    #[test]
    fn references_are_counted(count in 1u32..20) {
        let mut objects = table(a_device());
        let mut farewells = Vec::new();
        let mut memory = memory(0);
        for at in 1..=count {
            let added = AddRef::start(view(&mut objects, &mut farewells, &mut memory), (ComObject(THIS),));
            let counted = matches!(added, Ok(Step::Done(Answer { value, .. })) if value == at);
            prop_assert!(counted);
        }
        let id = objects.id(THIS).expect("番号");
        let asked = Release::start(view(&mut objects, &mut farewells, &mut memory), (ComObject(THIS),));
        let released = matches!(asked, Ok(Step::Ask(Releasing(asked), Released)) if asked == id);
        prop_assert!(released);
    }

    #[test]
    fn data_is_kept_under_its_name(value in any::<u32>()) {
        let mut objects = table(a_device());
        let mut farewells = Vec::new();
        let mut memory = named(UNKNOWN);
        for (at, byte) in (OUT..).zip(value.to_le_bytes()) {
            memory.insert(at, byte);
        }
        let set = (ComObject(THIS), Va::new(NAME), DataLength(4), Va::new(OUT));
        prop_assert!(SetPrivateData::start(view(&mut objects, &mut farewells, &mut memory), set).is_ok());
        let get = (ComObject(THIS), Va::new(NAME), Va::new(ROOM), Va::new(OUT.wrapping_add(16)));
        let got = GetPrivateData::start(view(&mut objects, &mut farewells, &mut memory), get);
        let copied = matches!(got, Ok(Step::Done(Answer { value: 0, .. })));
        prop_assert!(copied);
        prop_assert_eq!(words(&memory).get(4).copied(), Some(value));
        let removed = (ComObject(THIS), Va::new(NAME), DataLength(0), Va::new(0));
        let first = SetPrivateData::start(view(&mut objects, &mut farewells, &mut memory), removed);
        let second = SetPrivateData::start(view(&mut objects, &mut farewells, &mut memory), removed);
        let removed_once = matches!(first, Ok(Step::Done(Answer { value: 0, .. }))) && matches!(second, Ok(Step::Done(Answer { value: 1, .. })));
        prop_assert!(removed_once);
    }

    #[test]
    fn an_interface_is_held_before_the_old_one_is_dropped(first in 1u32..100, second in 101u32..200) {
        let mut objects = table(a_device());
        let mut farewells = Vec::new();
        let mut memory = named(UNKNOWN);
        for object in [first, second] {
            // オブジェクトは ROOM の番地を仮想関数の表に持つ。表の AddRef と Release の番地も読めるようにする。
            for (at, byte) in (object.wrapping_mul(16)..).zip(ROOM.to_le_bytes()) {
                memory.insert(at, byte);
            }
        }
        for at in ROOM..ROOM.wrapping_add(12) {
            memory.entry(at).or_insert(0);
        }
        let set = |object: u32| (ComObject(THIS), Va::new(NAME), ComObject(object.wrapping_mul(16)));
        let added = SetPrivateDataInterface::start(view(&mut objects, &mut farewells, &mut memory), set(first));
        let asked = matches!(added, Ok(Step::Ask(..)));
        prop_assert!(asked);
        let Ok(Step::Ask(invoke, next)) = SetPrivateDataInterface::start(view(&mut objects, &mut farewells, &mut memory), set(second)) else {
            return Err(TestCaseError::fail("AddRef を呼ぶ"));
        };
        prop_assert_eq!(invoke.args.first().cloned(), Some(sake_winapi::invoke::Argument::Value(second.wrapping_mul(16))));
        let returned = sake_winapi::invoke::Returned { value: 0, blocks: Vec::new() };
        let Ok(Step::Ask(invoke, _)) = SetPrivateDataInterface::resume(view(&mut objects, &mut farewells, &mut memory), next, returned) else {
            return Err(TestCaseError::fail("Release を呼ぶ"));
        };
        prop_assert_eq!(invoke.args.first().cloned(), Some(sake_winapi::invoke::Argument::Value(first.wrapping_mul(16))));
    }

    #[test]
    fn a_child_hands_out_its_device(_seed in any::<u8>()) {
        let mut objects = table(a_device());
        let mut farewells = Vec::new();
        let mut memory = memory(0);
        let asked = GetDevice::start(view(&mut objects, &mut farewells, &mut memory), (ComObject(THIS), Va::new(OUT)));
        let handed = matches!(asked, Ok(Step::Ask(Making { which: Which::Known(_), .. }, _)));
        prop_assert!(handed);
    }
}

/// 表に無い IID。
fn iid_is_not_named(guid: [u8; 16]) -> bool {
    crate::faces::iid(&guid).is_none()
}

proptest! {
    #[test]
    fn a_surface_gives_its_resource(index in any::<u32>()) {
        let (mut objects, _) = buffer_table(0);
        let mut farewells = Vec::new();
        let mut bytes = named(UNKNOWN);
        let at = OUT.saturating_add(4).saturating_add(index & 0xFF);
        let asked = GetSurfaceResource::start(view(&mut objects, &mut farewells, &mut bytes), (ComObject(THIS), Va::new(NAME), Va::new(OUT), Va::new(at)));
        let Ok(Step::Ask(_, next)) = asked else { return Err(TestCaseError::fail("面を見せない")) };
        let done = GetSurfaceResource::resume(view(&mut objects, &mut farewells, &mut bytes), next, 0x1234);
        prop_assert!(matches!(done, Ok(Step::Done(answer)) if answer == Answer::new(0)));
        prop_assert_eq!(Guest::sole(&mut bytes).read::<4>(Va::new(at)), Ok([0; 4]));
        prop_assert_eq!(words(&bytes).first().copied(), Some(0x1234));
    }
}

proptest! {
    #[test]
    fn only_the_first_back_buffer_is_given(index in 0u32..3) {
        let mut objects = crate::object::testing::a_swap_chain([2, 2]);
        let mut farewells = Vec::new();
        let mut bytes = named(UNKNOWN);
        let asked = GetSwapChainBuffer::start(view(&mut objects, &mut farewells, &mut bytes), (ComObject(THIS), sake_winapi::args::Index(index), Va::new(NAME), Va::new(OUT)));
        prop_assert_eq!(asked.as_ref().err(), None);
        prop_assert_eq!(matches!(asked, Ok(Step::Ask(_, _))), index == 0);
        prop_assert_eq!(matches!(asked, Ok(Step::Done(_))), index >= 1);
    }
}
