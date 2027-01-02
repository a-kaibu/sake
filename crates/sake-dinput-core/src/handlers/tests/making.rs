//! 作る、参照を数える、面を照会する。

use sake_winapi::encoding::Encoding;
use sake_winapi::portable::WordOut;
use proptest::prelude::*;
use sake_winapi::args::{ComObject, Hinstance, Revision};
use sake_winapi::guest::Va;
use sake_winapi::step::{Operation as _, Step};

use super::super::com::Com;
use super::super::factory::{Create, DirectInput8Create};
use super::super::unknown::{E_NOINTERFACE, QueryInterface, Release, add_ref};
use super::super::{Desks, encoding_of};
use super::{FakeDesk, OUT, THIS, World, value};
use crate::device::DI_OK;
use crate::object::{Face, Gear, Kind};

/// 借りるたびの [`FakeDesk`]。
struct FakeDesks;

impl Desks for FakeDesks {
    type Desk<'a> = &'a mut FakeDesk;
}

/// IID_IUnknown。
const UNKNOWN: [u8; 16] = sake_num::guid(0x0000_0000_0000_0000_C000_0000_0000_0046);

/// IID を置く。
fn put_iid(world: &mut World, at: u32, iid: [u8; 16]) {
    let (words, _) = iid.as_chunks::<4>();
    for (offset, word) in (0_u32..).step_by(4).zip(words) {
        world.put(at.wrapping_add(offset), u32::from_le_bytes(*word));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn a_new_object_is_written_to_the_output(version in 0_u32..0x900) {
        let mut world = World::new(Gear::Keyboard);
        put_iid(&mut world, OUT, UNKNOWN);
        let out = OUT.wrapping_add(0x100);
        let args = (Hinstance(0x40_0000), Revision(version), Va::new(OUT), WordOut::narrow(Va::new(out)), ComObject(0));
        let started = Create::<FakeDesks, DirectInput8Create>::start(world.view(), args);
        match started {
            Ok(Step::Ask(Com::New(Kind::Input(_), Face::Unknown), made)) => {
                prop_assert_eq!(version, 0x800);
                let done = Create::<FakeDesks, DirectInput8Create>::resume(world.view(), made, 0x900);
                let done = matches!(done, Ok(Step::Done(answer)) if answer.value == DI_OK);
                prop_assert!(done);
            }
            Ok(Step::Done(answer)) => prop_assert_ne!(answer.value, DI_OK),
            other => return Err(TestCaseError::fail(format!("{other:?}"))),
        }
    }

    #[test]
    fn an_interface_is_one_pointer_per_face(unknown: bool) {
        let mut world = World::new(Gear::Keyboard);
        put_iid(&mut world, OUT, if unknown { UNKNOWN } else { sake_num::guid(0x1234) });
        let out = Va::new(OUT.wrapping_add(0x100));
        let asked = QueryInterface::<FakeDesks>::start(world.view(), (THIS, Va::new(OUT), out));
        if unknown {
            let Ok(Step::Ask(Com::New(_, Face::Unknown), added)) = asked else { return Err(TestCaseError::fail("区画を作らない")) };
            let answered = QueryInterface::<FakeDesks>::resume(world.view(), added, 0x700);
            let answered = matches!(answered, Ok(Step::Done(answer)) if answer.value == DI_OK);
            prop_assert!(answered);
            prop_assert_eq!(encoding_of(&world.objects, 0x700), Encoding::Ansi);
            prop_assert_eq!(world.objects.face(THIS.0, Face::Unknown), Some(0x700));
        } else {
            let refused = matches!(asked, Ok(Step::Done(answer)) if answer.value == E_NOINTERFACE);
            prop_assert!(refused);
        }
    }

    #[test]
    fn references_are_counted_until_the_last(more in 0_u32..4) {
        let mut world = World::new(Gear::Keyboard);
        for count in 0..more {
            prop_assert_eq!(value(add_ref(world.view(), (THIS,))), count.saturating_add(2));
        }
        for left in (0..more).rev() {
            let released = Release::<FakeDesks>::start(world.view(), (THIS,));
            let released = matches!(released, Ok(Step::Done(answer)) if answer.value == left.saturating_add(1));
            prop_assert!(released);
        }
        let last = Release::<FakeDesks>::start(world.view(), (THIS,));
        let freeing = matches!(last, Ok(Step::Ask(Com::Free(address), _)) if address == THIS.0);
        prop_assert!(freeing);
    }
}
