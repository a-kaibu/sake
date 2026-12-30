//! クエリの方法を、装置とクエリを持つ小さな表で動かす。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::Guest;

use super::*;
use crate::common::table::Object;
use crate::d3d9::device::Device;
use crate::d3d9::state::State;
use sake_raster::geom::Size;

const DEVICE: u32 = 1;
const QUERY: u32 = 2;
const OTHER: u32 = 3;
const AT: u32 = 0x1000;
const LENGTH: usize = 0x3000;
const CLOCK: Clock = Clock { now: 77, frequency: 1000 };

/// 表と、ゲストのメモリ。
struct World {
    objects: Table<Kind, Private>,
    env: BTreeMap<u32, u8>,
}

impl World {
    fn new(asked: Asked) -> World {
        let state = State::new(false, Size { width: 4, height: 4 });
        let device = Device { factory: 9, creation: [0; 4], chain: 9, depth: None, target: 9, clip_status: [0; 2], palettes: BTreeMap::new(), gamma: Box::default(), implied: BTreeMap::new(), counting: BTreeMap::new(), state, lost: false, used_interval_one: false };
        let objects = [
            (DEVICE, Object::new(1, None, Kind::Device(Box::new(device)))),
            (QUERY, Object::new(1, Some(DEVICE), Kind::Query(Query::new(DEVICE, asked)))),
            (OTHER, Object::new(1, None, Kind::Factory)),
        ];
        World { objects: objects.into_iter().collect(), env: (AT..).take(LENGTH).map(|at| (at, 0)).collect() }
    }

    fn lent(&mut self) -> Calling<'_> {
        Calling { objects: &mut self.objects, guest: Guest::new(&mut self.env, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
    }

    fn issue(&mut self, flags: u32) -> Result<Answer, Halt> {
        issue(Issuing { objects: &mut self.objects, clock: CLOCK }, (ComObject(QUERY), Flags(flags)))
    }

    fn word(&self, at: u32) -> u32 {
        let byte = |offset: u32| self.env.get(&at.wrapping_add(offset)).copied().unwrap_or(0);
        u32::from_le_bytes([byte(0), byte(1), byte(2), byte(3)])
    }

    fn data(&mut self, length: u32) -> Result<Answer, Halt> {
        get_query_data(self.lent(), (ComObject(QUERY), Va::new(AT), DataLength(length), Flags(0)))
    }
}

fn answer(value: u32) -> Result<Answer, Halt> {
    Ok(Answer::new(value))
}

fn create(world: &mut World, this: u32, kind: u32, out: u32) -> Result<Step<NewChild, Va>, Halt> {
    CreateQuery::start(world.lent(), (ComObject(this), ValueType(kind), Va::new(out)))
}

#[test]
fn a_query_is_made_only_when_it_can_be() {
    let mut world = World::new(Asked::Event);
    assert!(matches!(create(&mut world, DEVICE, 1, AT), Ok(Step::Done(done)) if done == Answer::new(NOTAVAILABLE)));
    assert!(matches!(create(&mut world, DEVICE, 8, 0), Ok(Step::Done(done)) if done == Answer::new(D3D_OK)));
    let asked = create(&mut world, DEVICE, 9, AT).expect("作れる種類");
    let Step::Ask(made, out) = asked else { panic!("作る頼み") };
    assert_eq!((made.device, out), (DEVICE, Va::new(AT)));
    assert!(matches!(made.kind, Kind::Query(query) if query.asked() == Asked::Occlusion && query.device() == DEVICE));
    assert!(matches!(CreateQuery::resume(world.lent(), out, 0x55), Ok(Step::Done(done)) if done == Answer::new(D3D_OK)));
    assert_eq!(world.word(AT), 0x55);
    assert!(matches!(CreateQuery::resume(world.lent(), Va::new(8), 0x55), Err(halt) if halt == refused(D3d9Case::UnwritableOut)));
}

#[test]
fn only_queries_and_devices_are_taken() {
    let mut world = World::new(Asked::Event);
    assert!(matches!(create(&mut world, QUERY, 8, AT), Err(halt) if halt == refused(D3d9Case::NotDevice)));
    assert!(matches!(create(&mut world, 99, 8, AT), Err(halt) if halt == refused(D3d9Case::NotDirect3dObject)));
    assert_eq!(get_query_type(world.lent(), (ComObject(OTHER),)), Err(refused(D3d9Case::NotQuery)));
    assert_eq!(device_mut(&mut world.objects, QUERY).err(), Some(refused(D3d9Case::NotDevice)));
}

#[test]
fn the_device_comes_with_a_reference() {
    let mut world = World::new(Asked::Event);
    assert_eq!(get_query_device(world.lent(), (ComObject(QUERY), Va::new(AT))), answer(D3D_OK));
    assert_eq!((world.word(AT), world.objects.get(&DEVICE).map(|device| device.refs)), (DEVICE, Some(2)));
    assert!(matches!(get_query_device(world.lent(), (ComObject(QUERY), Va::new(8))), Err(Halt::Fault(_))));
}

#[test]
fn a_query_reports_its_type_and_size() {
    let mut world = World::new(Asked::Pressure);
    assert_eq!(get_query_type(world.lent(), (ComObject(QUERY),)), answer(19));
    assert_eq!(get_query_data_size(world.lent(), (ComObject(QUERY),)), answer(20));
}

#[test]
fn an_issued_query_counts_what_was_drawn() {
    let mut world = World::new(Asked::Occlusion);
    assert_eq!(world.issue(2), answer(D3D_OK));
    assert_eq!(world.data(4), answer(S_FALSE));
    let counted = &mut device_mut(&mut world.objects, DEVICE).expect("装置").counting;
    assert_eq!(counted.insert(QUERY, 5), Some(0));
    assert_eq!(world.issue(1), answer(D3D_OK));
    assert_eq!(world.data(4), answer(D3D_OK));
    assert_eq!(world.word(AT), 5);
    let mut pressure = World::new(Asked::Pressure);
    assert_eq!(pressure.issue(2), answer(D3D_OK));
    assert_eq!(pressure.data(4), answer(E_FAIL));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_long_answer_is_padded_with_zeroes(length in 0_u32..0x2800) {
        let mut world = World::new(Asked::Timestamp);
        prop_assert_eq!(world.issue(1), answer(D3D_OK));
        world.env.values_mut().for_each(|byte| *byte = 0xAA);
        prop_assert_eq!(world.data(length), answer(D3D_OK));
        for offset in 0..0x2800_u32 {
            let expected = if offset >= length { 0xAA } else { CLOCK.now.to_le_bytes().get(sake_num::host_len(offset)).copied().unwrap_or(0) };
            prop_assert_eq!(world.env.get(&AT.wrapping_add(offset)).copied(), Some(expected));
        }
    }
}
