//! 答えの受け取りと下限と捨てる方法の性質の試験。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_raster::shading::contents::Contents;
use sake_winapi::args::{ComObject, DataLength, Flags, SingleBits};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Operation, Step};

use super::*;
use crate::describe::buffer;
use crate::object::parts::Memory;
use crate::object::testing::{OUT, ROOM, THIS, a_device, contexts, memory, words};
use crate::query::{Asked, Progress, Query};

/// 資源の面。
const RESOURCE: u32 = 0x1100;
/// 問い合わせの面。
const QUERY: u32 = 0x1200;
/// 直ちの文脈の面。
const CONTEXT: u32 = 0x1300;

/// 装置の直ちの文脈 (面 [`CONTEXT`]) と、旗 `misc` のバッファと出来事の問い合わせ。
fn world(misc: u32) -> (Objects<Kind>, Id) {
    let (mut objects, context, _) = contexts(None);
    objects.show(context, Face::Main, CONTEXT).expect("文脈の面");
    let device = objects.id(THIS).expect("装置");
    let mut described = buffer([256, 0, 0, 0, 0, 0]).expect("バッファ");
    described.misc = misc;
    let id = objects.place(Kind::Child(Child::Resource(Box::new(described.holding(Memory::Host(Contents::default()))))), vec![device], Vec::new()).expect("資源");
    objects.show(id, Face::Main, RESOURCE).expect("面");
    let query = objects.place(Kind::Child(Child::Query(Query::new(Asked { kind: 0, misc: 0 }))), vec![device], Vec::new()).expect("問い合わせ");
    objects.show(query, Face::Main, QUERY).expect("面");
    (objects, query)
}

fn view<'a>(objects: &'a Objects<Kind>, memory: &'a mut BTreeMap<u32, u8>) -> Polling<'a> {
    Polling { objects, frequency: 10, guest: Guest::sole(memory) }
}

proptest! {
    #[test]
    fn data_is_ready_after_end(_seed in any::<u8>()) {
        let (mut objects, query) = world(0);
        let mut bytes = memory(0);
        let args = (ComObject(CONTEXT), ComObject(QUERY), Va::new(OUT), DataLength(4), Flags(0));
        prop_assert_eq!(get_data(view(&objects, &mut bytes), args), Ok(Answer::new(0x887A_0001)));
        if let Some(Kind::Child(Child::Query(found))) = objects.get_mut(query).map(|object| &mut object.kind) {
            found.advance(Progress::Ended(0));
        }
        prop_assert_eq!(get_data(view(&objects, &mut bytes), args), Ok(Answer::new(0)));
        prop_assert_eq!(words(&bytes), vec![1]);
        let ten = (ComObject(QUERY), Va::new(0), DataLength(0), Flags(0));
        prop_assert_eq!(get_data10(view(&objects, &mut bytes), ten), Ok(Answer::new(0)));
    }

    #[test]
    fn a_floor_is_kept_only_for_clamped_resources(floor in 1.0f32..100.0, clamped in any::<bool>()) {
        let (mut objects, _) = world(if clamped { MISC_CLAMP } else { 0 });
        let args = (ComObject(CONTEXT), ComObject(RESOURCE), SingleBits(floor.to_bits()));
        prop_assert_eq!(set_resource_min_lod(&mut objects, args), Ok(Answer::new(0)));
        let mut bytes = memory(0);
        let got = get_resource_min_lod(view(&objects, &mut bytes), (ComObject(CONTEXT), ComObject(RESOURCE)));
        let kept = if clamped { floor.to_bits() } else { 0 };
        prop_assert_eq!(got, Ok(Answer::single(kept)));
    }

    #[test]
    fn discarding_keeps_everything(_seed in any::<u8>()) {
        let (objects, _) = world(0);
        let mut bytes = memory(0);
        prop_assert_eq!(discard_resource(view(&objects, &mut bytes), (ComObject(CONTEXT), ComObject(RESOURCE))), Ok(Answer::new(0)));
        prop_assert!(discard_view(view(&objects, &mut bytes), (ComObject(CONTEXT), ComObject(RESOURCE))).is_err());
        prop_assert!(discard_view1(view(&objects, &mut bytes), (ComObject(CONTEXT), ComObject(ROOM), Va::new(0), Number(0))).is_err());
    }

    #[test]
    fn a_deferred_context_needs_a_multithread_device(flags in 0u32..3) {
        let objects = crate::object::testing::table(a_device());
        let mut bytes = memory(0);
        let creating = Creating { objects: &objects, guest: Guest::sole(&mut bytes) };
        let made = CreateDeferredContext::start(creating, (ComObject(THIS), Flags(flags), Va::new(OUT)));
        let asked = matches!(made, Ok(Step::Ask(Making { .. }, _)));
        prop_assert_eq!(asked, flags == 0);
    }
}
