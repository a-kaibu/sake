//! 資源に共通の方法を、装置・頂点バッファ・段の面を持つ小さな表で動かす。

use proptest::prelude::*;
use sake_winapi::args::DataLength;
use sake_winapi::args::Flags;

use super::private::{FreePrivateData, SetPrivateData, get_private_data};
use super::*;
use crate::common::lives::Freed;
use crate::common::{INVALIDCALL, MOREDATA, NOTFOUND, OUTOFMEMORY};
use crate::d3d9::object::{Buffer, ComKind, VolumeLevel};
use crate::d3d9::world::{AT, DEVICE, NOWHERE, World, answer};

const BUFFER: u32 = 2;
const LEVEL: u32 = 3;
const FACTORY: u32 = 4;
const VOLUME: u32 = 5;
const BASE: u32 = 0x9000;
const KEY: u32 = AT;
const DATA: u32 = AT.wrapping_add(0x100);
const SIZE: u32 = AT.wrapping_add(0x200);
const OUT: u32 = AT.wrapping_add(0x300);

fn world(pool: u32) -> World {
    let buffer = Buffer { device: DEVICE, length: 16, usage: 0, form: 0, pool, base: Va::new(BASE) };
    let mut world = World::with([(BUFFER, Kind::VertexBuffer(buffer)), (LEVEL, Kind::Surface(Surface::Level { texture: BUFFER, level: 0, face: 0 })), (FACTORY, Kind::Factory), (VOLUME, Kind::Volume(VolumeLevel { texture: BUFFER, level: 0 }))]);
    // 装置は、頂点バッファの取った参照も持つ。
    assert_eq!(add_ref(world.lent(), (ComObject(DEVICE),)), answer(2));
    world
}

fn object(at: u32) -> (ComObject,) {
    (ComObject(at),)
}

fn set(world: &mut World, data: u32, size: u32, flags: u32) -> Result<(u32, Cleanup<Va>), Halt> {
    SetPrivateData::run(world.lent(), (ComObject(BUFFER), Va::new(KEY), Va::new(data), DataLength(size), Flags(flags)))
}

fn get(world: &mut World, data: u32) -> Result<Answer, Halt> {
    get_private_data(world.lent(), (ComObject(BUFFER), Va::new(KEY), Va::new(data), Va::new(SIZE)))
}

fn free(world: &mut World) -> Result<(u32, Cleanup<Va>), Halt> {
    FreePrivateData::run(world.lent(), (ComObject(BUFFER), Va::new(KEY)))
}

#[test]
fn references_come_and_go() {
    let mut world = world(0);
    assert_eq!(add_ref(world.lent(), object(BUFFER)), answer(2));
    assert_eq!(LetGo::run(world.lent(), object(BUFFER)), Ok((1, Cleanup::default())));
    let (left, cleanup) = LetGo::run(world.lent(), object(BUFFER)).expect("手放せる");
    assert_eq!((left, world.refs(BUFFER), world.refs(DEVICE)), (0, None, Some(1)));
    assert!(cleanup.into_order().contains(&Freed::Memory(Va::new(BASE))));
    assert_eq!(add_ref(world.lent(), object(99)), Err(refused(D3d9Case::NotDirect3dObject)));
}

#[test]
fn only_known_interfaces_are_given() {
    let mut world = world(0);
    let identities = ComKind::VertexBuffer.identities().expect("番号を測った種類");
    for wanted in identities.iter().copied().chain([IID_UNKNOWN]) {
        world.put(KEY, &wanted);
        assert_eq!(query_interface(world.lent(), (ComObject(BUFFER), Va::new(KEY), Va::new(OUT))), answer(D3D_OK));
        assert_eq!(world.word(OUT), BUFFER);
    }
    world.put(KEY, &[1, 2, 3, 4]);
    assert_eq!(query_interface(world.lent(), (ComObject(BUFFER), Va::new(KEY), Va::new(OUT))), answer(NOINTERFACE));
    assert_eq!(world.word(OUT), 0);
    assert_eq!(query_interface(world.lent(), (ComObject(BUFFER), Va::new(NOWHERE), Va::new(OUT))), Err(refused(D3d9Case::UnreadableArgs)));
}

#[test]
fn a_surface_is_kept_by_its_texture_or_device() {
    let mut world = world(0);
    world.put(KEY, &IID_UNKNOWN);
    let args = |this| (ComObject(this), Va::new(KEY), Va::new(OUT));
    assert_eq!(get_container(world.lent(), args(LEVEL)), answer(D3D_OK));
    assert_eq!((world.word(OUT), world.refs(BUFFER)), (BUFFER, Some(2)));
    assert_eq!(get_container(world.lent(), args(BUFFER)), Err(refused(D3d9Case::NotSurface)));
    assert_eq!(get_volume_container(world.lent(), args(BUFFER)), Err(refused(D3d9Case::NotTexture)));
}

#[test]
fn the_device_comes_with_a_reference() {
    let mut world = world(0);
    assert_eq!(get_device(world.lent(), (ComObject(LEVEL), Va::new(OUT))), answer(D3D_OK));
    assert_eq!((world.word(OUT), world.refs(DEVICE)), (DEVICE, Some(3)));
    assert_eq!(get_device(world.lent(), (ComObject(FACTORY), Va::new(OUT))), Err(refused(D3d9Case::NotDirect3dObject)));
    assert_eq!(pre_load(world.lent(), object(BUFFER)), answer(0));
    assert_eq!(pre_load(world.lent(), object(DEVICE)), Err(refused(D3d9Case::NotDirect3dObject)));
    assert_eq!(get_device(world.lent(), (ComObject(BUFFER), Va::new(NOWHERE))), Err(refused(D3d9Case::UnwritableOut)));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn only_managed_resources_keep_a_priority(pool in 0u32..4, first in any::<u32>(), second in any::<u32>()) {
        let mut world = world(pool);
        let kept = |value| if pool == POOL_MANAGED { value } else { 0 };
        prop_assert_eq!(set_priority(world.lent(), (ComObject(BUFFER), Number(first))), answer(0));
        prop_assert_eq!(set_priority(world.lent(), (ComObject(BUFFER), Number(second))), answer(kept(first)));
        prop_assert_eq!(get_priority(world.lent(), object(BUFFER)), answer(kept(second)));
        prop_assert_eq!(get_priority(world.lent(), object(LEVEL)), answer(0));
        prop_assert_eq!(get_priority(world.lent(), object(FACTORY)), Err(refused(D3d9Case::NotDirect3dObject)));
    }

    #[test]
    fn a_volume_answers_as_its_texture(iid in prop_oneof![Just(IID_UNKNOWN), any::<[u32; 4]>()]) {
        let mut world = world(0);
        world.put(KEY, &iid);
        let known = iid == IID_UNKNOWN || ComKind::VertexBuffer.identities().is_some_and(|identities| identities.contains(&iid));
        let args = (ComObject(VOLUME), Va::new(KEY), Va::new(OUT));
        prop_assert_eq!(get_volume_container(world.lent(), args), answer(if known { D3D_OK } else { NOINTERFACE }));
        prop_assert_eq!(world.word(OUT), if known { BUFFER } else { 0 });
    }

    #[test]
    fn private_bytes_come_back(bytes in prop::collection::vec(any::<u8>(), 1..40)) {
        let mut world = world(0);
        world.put(KEY, &[1, 2, 3, 4]);
        let length = u32::try_from(bytes.len()).expect("短い");
        world.env.extend((DATA..).zip(bytes.iter().copied()));
        prop_assert_eq!(set(&mut world, DATA, length, 0), Ok((D3D_OK, Cleanup::default())));
        world.put(SIZE, &[0]);
        prop_assert_eq!(get(&mut world, OUT), answer(MOREDATA));
        prop_assert_eq!(world.word(SIZE), length);
        prop_assert_eq!(get(&mut world, OUT), answer(D3D_OK));
        let found: Vec<u8> = (OUT..).take(bytes.len()).filter_map(|at| world.env.get(&at).copied()).collect();
        prop_assert_eq!(found, bytes);
        prop_assert_eq!(free(&mut world), Ok((D3D_OK, Cleanup::default())));
        prop_assert_eq!(free(&mut world), Ok((NOTFOUND, Cleanup::default())));
        prop_assert_eq!(get(&mut world, OUT), answer(NOTFOUND));
        prop_assert_eq!(set(&mut world, DATA, 0, 0), Ok((OUTOFMEMORY, Cleanup::default())));
    }
}

#[test]
fn an_interface_is_referenced_while_kept() {
    let mut world = world(0);
    world.put(KEY, &[1, 2, 3, 4]);
    assert_eq!(set(&mut world, FACTORY, 8, 1), Ok((INVALIDCALL, Cleanup::default())));
    assert_eq!(set(&mut world, FACTORY, 4, 1), Ok((D3D_OK, Cleanup::default())));
    assert_eq!(world.refs(FACTORY), Some(2));
    world.put(SIZE, &[4]);
    assert_eq!(get(&mut world, OUT), answer(D3D_OK));
    assert_eq!((world.word(OUT), world.refs(FACTORY)), (FACTORY, Some(3)));
    assert_eq!(set(&mut world, DATA, 0, 0), Ok((OUTOFMEMORY, Cleanup::default())));
    assert_eq!(world.refs(FACTORY), Some(2));
    assert_eq!(set(&mut world, DATA, 1, 2), Err(refused(D3d9Case::PrivateData)));
}
