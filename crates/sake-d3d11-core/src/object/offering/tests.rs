//! 資源の並びの方法の性質の試験。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_raster::shading::contents::Contents;
use sake_winapi::args::{ComObject, Param};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::*;
use crate::describe::buffer;
use crate::faces::Face;
use crate::object::parts::Memory;
use crate::object::testing::{OUT, ROOM, THIS, a_device, memory, table, words};

/// 資源の面。
const RESOURCE: u32 = 0x1100;

/// 装置 (面 [`THIS`]) とバッファ (面 [`RESOURCE`]) の表と、[`ROOM`] に資源の面を並べたメモリ。
fn world() -> (Objects<Kind>, BTreeMap<u32, u8>) {
    let mut objects = table(a_device());
    let device = objects.id(THIS).expect("番号");
    let resource = buffer([256, 0, 0, 0, 0, 0]).expect("バッファ").holding(Memory::Host(Contents::default()));
    let id = objects.place(Kind::Child(Child::Resource(Box::new(resource))), vec![device], Vec::new()).expect("資源");
    objects.show(id, Face::Main, RESOURCE).expect("面");
    (objects, memory(RESOURCE))
}

fn view<'a>(objects: &'a mut Objects<Kind>, memory: &'a mut BTreeMap<u32, u8>) -> Offering<'a> {
    Offering { objects, guest: Guest::sole(memory) }
}

proptest! {
    #[test]
    fn residency_is_told_for_each_resource(_seed in any::<u8>()) {
        let (mut objects, mut memory) = world();
        let asked = query_residency(view(&mut objects, &mut memory), (ComObject(THIS), Va::new(ROOM), Va::new(OUT), Param(1)));
        prop_assert_eq!(asked, Ok(Answer::new(0)));
        prop_assert_eq!(words(&memory), vec![2]);
    }

    #[test]
    fn offered_resources_are_reclaimed_once(priority in 0u32..6) {
        let (mut objects, mut memory) = world();
        let offer = (ComObject(THIS), Param(1), Va::new(ROOM), Param(priority));
        let offered = offer_resources(view(&mut objects, &mut memory), offer).expect("装置").value;
        let taken = (1..=3).contains(&priority);
        prop_assert_eq!(offered == 0, taken);
        let reclaim = (ComObject(THIS), Param(1), Va::new(ROOM), Va::new(OUT));
        let first = reclaim_resources(view(&mut objects, &mut memory), reclaim).expect("装置").value;
        let second = reclaim_resources(view(&mut objects, &mut memory), reclaim).expect("装置").value;
        prop_assert_eq!((first == 0, second == 0), (taken, false));
    }
}
