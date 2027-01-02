//! クエリの方法を、装置とクエリを持つ小さな表で動かす。

use proptest::prelude::*;

use super::*;
use crate::d3d9::making::Creating;
use sake_winapi::step::{Operation, Step};
use crate::d3d9::world::{AT, DEVICE, NOWHERE, World, answer};

const QUERY: u32 = 2;
const OTHER: u32 = 3;
const CLOCK: Clock = Clock { now: 77, frequency: 1000 };

fn asking(asked: Asked) -> World {
    World::with([(QUERY, Kind::Query(Query::new(DEVICE, asked))), (OTHER, Kind::Factory)])
}

fn issued(world: &mut World, flags: u32) -> Result<Answer, Halt> {
    issue(Issuing { objects: &mut world.objects, clock: CLOCK }, (ComObject(QUERY), Flags(flags)))
}

fn data(world: &mut World, length: u32) -> Result<Answer, Halt> {
    get_query_data(world.lent(), (ComObject(QUERY), Va::new(AT), DataLength(length), Flags(0)))
}

fn create(world: &mut World, this: u32, kind: u32, out: u32) -> Result<Step<NewChild, Va>, Halt> {
    Creating::<CreateQuery>::start(world.lent(), (ComObject(this), ValueType(kind), Va::new(out)))
}

#[test]
fn a_query_is_made_only_when_it_can_be() {
    let mut world = asking(Asked::Event);
    assert!(matches!(create(&mut world, DEVICE, 1, AT), Ok(Step::Done(done)) if done == Answer::new(NOTAVAILABLE)));
    assert!(matches!(create(&mut world, DEVICE, 8, 0), Ok(Step::Done(done)) if done == Answer::new(D3D_OK)));
    let asked = create(&mut world, DEVICE, 9, AT).expect("作れる種類");
    let Step::Ask(made, out) = asked else { panic!("作る頼み") };
    assert_eq!((made.device, out), (DEVICE, Va::new(AT)));
    assert!(matches!(made.kind.ready(), Kind::Query(query) if query.asked() == Asked::Occlusion && query.device() == DEVICE));
    assert!(matches!(Creating::<CreateQuery>::resume(world.lent(), out, 0x55), Ok(Step::Done(done)) if done == Answer::new(D3D_OK)));
    assert_eq!(world.word(AT), 0x55);
    assert!(matches!(Creating::<CreateQuery>::resume(world.lent(), Va::new(NOWHERE), 0x55), Err(halt) if halt == refused(D3d9Case::UnwritableOut)));
}

#[test]
fn only_queries_and_devices_are_taken() {
    let mut world = asking(Asked::Event);
    assert!(matches!(create(&mut world, QUERY, 8, AT), Err(halt) if halt == refused(D3d9Case::NotDevice)));
    assert!(matches!(create(&mut world, 99, 8, AT), Err(halt) if halt == refused(D3d9Case::NotDirect3dObject)));
    assert_eq!(get_query_type(world.lent(), (ComObject(OTHER),)), Err(refused(D3d9Case::NotQuery)));
    assert_eq!(device_mut(&mut world.objects, QUERY).err(), Some(refused(D3d9Case::NotDevice)));
}

#[test]
fn the_device_comes_with_a_reference() {
    let mut world = asking(Asked::Event);
    assert_eq!(get_query_device(world.lent(), (ComObject(QUERY), Va::new(AT))), answer(D3D_OK));
    assert_eq!((world.word(AT), world.refs(DEVICE)), (DEVICE, Some(2)));
    assert!(matches!(get_query_device(world.lent(), (ComObject(QUERY), Va::new(NOWHERE))), Err(Halt::Fault(_))));
}

#[test]
fn a_query_reports_its_type_and_size() {
    let mut world = asking(Asked::Pressure);
    assert_eq!(get_query_type(world.lent(), (ComObject(QUERY),)), answer(19));
    assert_eq!(get_query_data_size(world.lent(), (ComObject(QUERY),)), answer(20));
}

#[test]
fn an_issued_query_counts_what_was_drawn() {
    let mut world = asking(Asked::Occlusion);
    assert_eq!(issued(&mut world, 2), answer(D3D_OK));
    assert_eq!(data(&mut world, 4), answer(S_FALSE));
    let counted = &mut device_mut(&mut world.objects, DEVICE).expect("装置").counting;
    assert_eq!(counted.insert(QUERY, 5), Some(0));
    assert_eq!(issued(&mut world, 1), answer(D3D_OK));
    assert_eq!(data(&mut world, 4), answer(D3D_OK));
    assert_eq!(world.word(AT), 5);
    let mut pressure = asking(Asked::Pressure);
    assert_eq!(issued(&mut pressure, 2), answer(D3D_OK));
    assert_eq!(data(&mut pressure, 4), answer(E_FAIL));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_long_answer_is_padded_with_zeroes(length in 0_u32..0x2800) {
        let mut world = asking(Asked::Timestamp);
        prop_assert_eq!(issued(&mut world, 1), answer(D3D_OK));
        world.env.extend((AT..).take(0x2800).map(|at| (at, 0xAA)));
        prop_assert_eq!(data(&mut world, length), answer(D3D_OK));
        for offset in 0..0x2800_u32 {
            let expected = if offset >= length { 0xAA } else { CLOCK.now.to_le_bytes().get(sake_num::host_len(offset)).copied().unwrap_or(0) };
            prop_assert_eq!(world.env.get(&AT.wrapping_add(offset)).copied(), Some(expected));
        }
    }
}
