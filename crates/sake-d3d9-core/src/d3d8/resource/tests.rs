//! 資源の方法を、装置・テクスチャ・段・面を持つ小さな表で動かす。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, DataLength, Flags, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::*;
use crate::common::lives::Remains;
use crate::d3d8::words::read_words;
use crate::common::{MOREDATA, NOTFOUND, OUTOFMEMORY};

const DEVICE: u32 = 1;
const TEXTURE: u32 = 2;
const LEVEL: u32 = 3;
const SURFACE: u32 = 4;
pub(crate) const AT: u32 = 0x1000;
const LENGTH: usize = 0x400;
const KEY: u32 = AT;
const DATA: u32 = AT.wrapping_add(0x100);
const SIZE: u32 = AT.wrapping_add(0x200);
const OUT: u32 = AT.wrapping_add(0x300);
const IDENTITY: Guid = [5, 6, 7, 8];

pub(crate) enum Thing {
    Factory,
    Device,
    Texture(u32),
    Level,
    Surface,
}

impl Counting<Vec<u8>> for Thing {
    fn part_of(&self) -> Option<u32> {
        matches!(self, Thing::Level).then_some(TEXTURE)
    }

    fn remains(self, _: u32, _: &mut Table<Self>) -> Result<Remains<Va>, Refused> {
        Ok(Remains::nothing())
    }
}

impl Described for Thing {
    fn identities(&self) -> &'static [Guid] {
        &[IDENTITY]
    }

    fn resource(&self) -> Option<Resource> {
        match self {
            Thing::Texture(pool) => Some(Resource { kind: 3, pool: Some(*pool) }),
            Thing::Factory | Thing::Device | Thing::Level | Thing::Surface => None,
        }
    }

    fn container(&self) -> Container {
        match self {
            Thing::Level => Container::Level(TEXTURE),
            Thing::Surface => Container::Surface,
            Thing::Factory | Thing::Device | Thing::Texture(_) => Container::Other,
        }
    }

    fn is_factory(&self) -> bool {
        matches!(self, Thing::Factory)
    }
}

/// 表と、ゲストのメモリ。
pub(crate) struct World<K> {
    pub(crate) objects: Table<K>,
    env: BTreeMap<u32, u8>,
}

impl<K> World<K> {
    /// `objects` の表と、`AT` からの 0 のメモリ。
    pub(crate) fn over<const N: usize>(objects: [(u32, Object<K>); N]) -> World<K> {
        World { objects: objects.into_iter().collect(), env: (AT..).take(LENGTH).map(|at| (at, 0)).collect() }
    }

    pub(crate) fn lent(&mut self) -> Resourcing<'_, K> {
        Resourcing { objects: &mut self.objects, guest: Guest::new(&mut self.env, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
    }

    /// `at` から `length` バイトの 0 を足す。
    pub(crate) fn map(&mut self, at: u32, length: usize) {
        self.env.extend((at..).take(length).map(|at| (at, 0)));
    }

    fn put(&mut self, at: u32, bytes: &[u8]) {
        for (at, byte) in (at..).zip(bytes) {
            self.env.insert(at, *byte);
        }
    }

    fn put_words(&mut self, at: u32, words: &[u32]) {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        self.put(at, &bytes);
    }

    fn word(&mut self, at: u32) -> u32 {
        u32::from_le_bytes(self.lent().guest.read(Va::new(at)).expect("読める番地"))
    }

    /// `from` からの `N` 語。
    pub(crate) fn read<const N: usize>(&mut self, from: u32) -> [u32; N] {
        read_words(&mut self.lent().guest, Va::new(from)).expect("読める番地")
    }

    fn refs(&self, at: u32) -> Option<u32> {
        self.objects.get(&at).map(|object| object.refs)
    }
}

impl World<Thing> {
    fn new(pool: u32) -> World<Thing> {
        World::over([
            (DEVICE, Object::new(1, None, Thing::Device)),
            (TEXTURE, Object::new(1, Some(DEVICE), Thing::Texture(pool))),
            (LEVEL, Object::new(0, None, Thing::Level)),
            (SURFACE, Object::new(1, Some(DEVICE), Thing::Surface)),
        ])
    }
}

fn answer(value: u32) -> Result<Answer, Halt> {
    Ok(Answer::new(value))
}

fn at(object: u32) -> ComObject {
    ComObject(object)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn only_known_interfaces_are_given(wanted in prop_oneof![Just(IDENTITY), Just(IID_UNKNOWN), any::<[u32; 4]>()]) {
        let mut world = World::new(POOL_MANAGED);
        world.put_words(KEY, &wanted);
        let known = wanted == IDENTITY || wanted == IID_UNKNOWN;
        prop_assert_eq!(query_interface(world.lent(), (at(TEXTURE), Va::new(KEY), Va::new(OUT))), answer(if known { D3D_OK } else { NOINTERFACE }));
        prop_assert_eq!(world.word(OUT), if known { TEXTURE } else { 0 });
        prop_assert_eq!(world.refs(TEXTURE), Some(if known { 2 } else { 1 }));
    }

    #[test]
    fn a_surface_is_kept_by_its_texture_or_device(level in any::<bool>()) {
        let mut world = World::new(POOL_MANAGED);
        world.put_words(KEY, &IID_UNKNOWN);
        let (from, container) = if level { (LEVEL, TEXTURE) } else { (SURFACE, DEVICE) };
        prop_assert_eq!(get_container(world.lent(), (at(from), Va::new(KEY), Va::new(OUT))), answer(D3D_OK));
        prop_assert_eq!(world.word(OUT), container);
        prop_assert_eq!(get_container(world.lent(), (at(DEVICE), Va::new(KEY), Va::new(OUT))), Err(refused(D3d8Case::NotDirect3dObject)));
    }

    #[test]
    fn the_device_comes_with_a_reference(times in 1u32..5, from in prop_oneof![Just(TEXTURE), Just(LEVEL), Just(SURFACE)]) {
        let mut world = World::new(POOL_MANAGED);
        for _ in 0..times {
            prop_assert_eq!(get_device(world.lent(), (at(from), Va::new(OUT))), answer(D3D_OK));
        }
        prop_assert_eq!(world.word(OUT), DEVICE);
        prop_assert_eq!(world.refs(DEVICE), Some(times.saturating_add(1)));
    }

    #[test]
    fn only_resources_have_a_type_and_priority(pool in 0u32..4, first in any::<u32>(), second in any::<u32>()) {
        let mut world = World::new(pool);
        let managed = pool == POOL_MANAGED;
        prop_assert_eq!(get_type(world.lent(), (at(TEXTURE),)), answer(3));
        prop_assert_eq!(set_priority(world.lent(), (at(TEXTURE), Number(first))), answer(0));
        prop_assert_eq!(set_priority(world.lent(), (at(TEXTURE), Number(second))), answer(if managed { first } else { 0 }));
        prop_assert_eq!(get_priority(world.lent(), (at(TEXTURE),)), answer(if managed { second } else { 0 }));
        prop_assert_eq!(pre_load(world.lent(), (at(TEXTURE),)), answer(0));
        prop_assert_eq!(get_type(world.lent(), (at(SURFACE),)), Err(refused(D3d8Case::NotDirect3dObject)));
        prop_assert_eq!(get_priority(world.lent(), (at(SURFACE),)), Err(refused(D3d8Case::NotDirect3dObject)));
        prop_assert_eq!(pre_load(world.lent(), (at(DEVICE),)), Err(refused(D3d8Case::NotDirect3dObject)));
    }

    #[test]
    fn private_data_comes_back(bytes in proptest::collection::vec(any::<u8>(), 0..32), room in 0u32..40, key in any::<[u32; 4]>()) {
        let mut world = World::new(POOL_MANAGED);
        let len = u32::try_from(bytes.len()).expect("32 まで");
        world.put_words(KEY, &key);
        world.put(DATA, &bytes);
        let stored = set_private_data(world.lent(), (at(TEXTURE), Va::new(KEY), Va::new(DATA), DataLength(len), Flags(0)));
        prop_assert_eq!(stored, answer(if len == 0 { OUTOFMEMORY } else { D3D_OK }));
        world.put_words(SIZE, &[room]);
        let wanted = if room < len { MOREDATA } else { D3D_OK };
        prop_assert_eq!(get_private_data(world.lent(), (at(TEXTURE), Va::new(KEY), Va::new(OUT), Va::new(SIZE))), answer(wanted));
        prop_assert_eq!(world.word(SIZE), len);
        if room >= len {
            for (at, byte) in (OUT..).zip(&bytes) {
                prop_assert_eq!(world.env.get(&at), Some(byte));
            }
        }
        prop_assert_eq!(free_private_data(world.lent(), (at(TEXTURE), Va::new(KEY))), answer(D3D_OK));
        prop_assert_eq!(free_private_data(world.lent(), (at(TEXTURE), Va::new(KEY))), answer(NOTFOUND));
        prop_assert_eq!(get_private_data(world.lent(), (at(TEXTURE), Va::new(KEY), Va::new(OUT), Va::new(SIZE))), answer(NOTFOUND));
    }
}
