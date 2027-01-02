mod buffered;
mod enumerating;
mod forcing;
mod making;

use sake_ordered::BTreeMap;

use proptest::prelude::*;
use sake_input_core::dinput::custom::{self, Custom};
use sake_input_core::dinput::layout::Layout;
use kome::{InstanceId, ObjectId};
use sake_input_core::dinput::queue::{Buffer, Item, Read, Stamp, Taking};
use sake_user32_core::pointer::Travel;
use sake_winapi::args::{ComObject, DataLength, Flags, Handle, Hwnd};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::format::set_data_format;
use super::holding::{acquire, set_cooperative_level, unacquire};
use super::reading::{get_capabilities, get_device_state, poll};
use super::{Desk, Listening, View, custom_at, gear_kind, shape};
use crate::appdata::AppData;
use crate::cases::Dinput8Case;
use crate::device::{DIERR_ACQUIRED, DIERR_INVALIDPARAM, DIERR_NOTACQUIRED, Device, Front};
use crate::object::{Edition, Face, Gear, Kind, Objects};

/// 装置のポインタ。
const THIS: ComObject = ComObject(0x100);
/// 出力先。
const OUT: u32 = 0x2000;

/// 一つのウィンドウと一つの行き先を持つ user32 の代わり。
#[derive(Default)]
struct FakeDesk {
    travel: Travel,
    opened: u32,
    stopped: u32,
    queued: u32,
}

impl Desk for &mut FakeDesk {
    fn detached(&self, _: u32) -> bool {
        false
    }

    fn front(&self, window: Option<Hwnd>) -> Front {
        Front { hwnd: Some(Hwnd(1)), losses: window.map(|_| 0) }
    }

    fn events(&self, _: Gear) -> u64 {
        0
    }

    fn buttons(&self) -> [u8; 3] {
        [0x80, 0, 0]
    }

    fn keys_since(&self, _: u64) -> [u8; 256] {
        [0; 256]
    }

    fn travel(&self, _: Edition, _: u32) -> Travel {
        self.travel
    }

    fn left(&self, _: Edition, _: Option<Hwnd>, _: u32) -> Option<Travel> {
        None
    }

    fn attachable(&self, hwnd: Hwnd) -> Option<bool> {
        match hwnd.0 {
            1 => Some(true),
            2 => Some(false),
            _ => None,
        }
    }

    fn stop(&mut self, _: u32) {
        self.stopped = self.stopped.saturating_add(1);
    }

    fn buffer(&self, _: u32) -> Option<Buffer> {
        None
    }

    fn close(&mut self, _: u32) {}

    fn open(&mut self, _: Listening) -> u32 {
        self.opened = self.opened.saturating_add(1);
        self.opened
    }

    fn read(&mut self, _: u32, Taking { want, .. }: Taking) -> Option<Read> {
        let items = (0..self.queued.min(want)).map(|at| Item { offset: at, data: 0x80, stamp: Stamp { time: 5, sequence: at } }).collect();
        Some(Read { overflowed: self.queued > want, items })
    }

    fn image_of(&self, at: u32) -> Option<u32> {
        (0x40_0000..0x50_0000).contains(&at).then_some(0x40_0000)
    }

    fn event(&self, handle: Handle) -> Option<ObjectId> {
        (handle.0 == 4).then(|| ObjectId::saved(7, core::num::NonZeroU32::MIN, InstanceId::new(1)))
    }
}

/// 一つの装置とそのメモリ。
struct World {
    memory: BTreeMap<u32, u8>,
    objects: Objects,
    formats: Vec<Custom>,
    app: AppData,
    acquired: bool,
    desk: FakeDesk,
}

impl World {
    fn new(gear: Gear) -> World {
        let mut objects = Objects::default();
        objects.insert(Face::Ansi, THIS.0, Kind::Device(Edition::Eight, gear, Device::NEW));
        let memory = (0..0x400).map(|at| (OUT.wrapping_add(at), 0)).collect();
        World { memory, objects, formats: Vec::new(), app: AppData::default(), acquired: false, desk: FakeDesk::default() }
    }

    fn view(&mut self) -> View<'_, &mut FakeDesk> {
        View { guest: Guest::sole(&mut self.memory), objects: &mut self.objects, formats: &mut self.formats, app: &mut self.app, acquired: &mut self.acquired, word: sake_winapi::word::Word::Narrow, desk: &mut self.desk }
    }

    fn put(&mut self, at: u32, word: u32) {
        for (byte, value) in (0..4).zip(word.to_le_bytes()) {
            self.memory.insert(at.wrapping_add(byte), value);
        }
    }

    fn keep(&mut self, layout: Layout) {
        let device = crate::object::device(&mut self.objects, THIS.0).unwrap();
        assert_eq!(device.set_format(Front { hwnd: None, losses: None }, layout), 0);
    }
}

/// 戻り値。
fn value(answer: Result<Answer, Halt>) -> u32 {
    answer.unwrap().value
}

#[test]
fn the_level_is_set_while_idle() {
    let mut world = World::new(Gear::Keyboard);
    assert_eq!(value(set_cooperative_level(world.view(), (THIS, Hwnd(1), Flags(0x6)))), 0);
    assert_eq!(value(set_cooperative_level(world.view(), (THIS, Hwnd(2), Flags(0x6)))), 0x8007_0006);
    let missing = set_cooperative_level(world.view(), (THIS, Hwnd(3), Flags(0x6)));
    assert_eq!(missing, Err(Halt::Refused(Dinput8Case::MissingWindow.into())));
    assert_eq!(set_cooperative_level(world.view(), (ComObject(4), Hwnd(1), Flags(0x6))), Err(Halt::Refused(Dinput8Case::NotDevice.into())));
}

#[test]
fn acquiring_needs_a_format() {
    let mut world = World::new(Gear::Keyboard);
    assert_eq!(value(acquire(world.view(), (THIS,))), DIERR_INVALIDPARAM);
    world.keep(Layout::Keyboard);
    assert_eq!(value(acquire(world.view(), (THIS,))), 0);
    assert!(world.acquired);
    assert_eq!(value(set_cooperative_level(world.view(), (THIS, Hwnd(1), Flags(0x6)))), DIERR_ACQUIRED);
    assert_eq!(value(unacquire(world.view(), (THIS,))), 0);
    assert_eq!(world.desk.stopped, 1);
}

#[test]
fn capabilities_need_a_known_size() {
    let mut world = World::new(Gear::Mouse(Travel::default()));
    assert_eq!(value(get_capabilities(world.view(), (THIS, Va::new(0)))), 0x8000_4003);
    world.put(OUT, 1);
    assert_eq!(value(get_capabilities(world.view(), (THIS, Va::new(OUT)))), DIERR_INVALIDPARAM);
    world.put(OUT, 44);
    assert_eq!(value(get_capabilities(world.view(), (THIS, Va::new(OUT)))), 0);
}

#[test]
fn a_format_is_checked_before_it_is_kept() {
    let mut world = World::new(Gear::Keyboard);
    assert_eq!(value(set_data_format(world.view(), (THIS, Va::new(0)))), 0x8000_4003);
    world.put(OUT, 1);
    assert_eq!(value(set_data_format(world.view(), (THIS, Va::new(OUT)))), DIERR_INVALIDPARAM);
}

#[test]
fn a_custom_layout_is_read_from_the_table() {
    let mut device = Device::NEW;
    assert_eq!(shape(&[], device).map(|shape| shape.is_none()), Ok(true));
    assert_eq!(device.set_format(Front { hwnd: None, losses: None }, Layout::Custom { number: 0, size: 4 }), 0);
    assert!(shape(&[], device).is_err());
}

#[test]
fn a_gear_has_one_name() {
    assert_eq!(gear_kind(Gear::Keyboard), custom::Kind::Keyboard);
    assert_eq!(gear_kind(Gear::Mouse(Travel::default())), custom::Kind::Mouse);
}

proptest! {
    #[test]
    fn a_mouse_state_reports_its_movement(x in -100_i32..100, y in -100_i32..100) {
        let mut world = World::new(Gear::Mouse(Travel::default()));
        prop_assert_eq!(value(poll(world.view(), (THIS,))), DIERR_NOTACQUIRED);
        world.keep(Layout::Mouse);
        prop_assert_eq!(value(acquire(world.view(), (THIS,))), 0);
        world.desk.travel = Travel { x, y, wheel: 0 };
        prop_assert_eq!(value(get_device_state(world.view(), (THIS, DataLength(16), Va::new(OUT)))), 0);
        let read = |world: &World, at: u32| i32::from_le_bytes(core::array::from_fn(|byte| *world.memory.get(&OUT.wrapping_add(at).wrapping_add(u32::try_from(byte).unwrap())).unwrap()));
        prop_assert_eq!([read(&world, 0), read(&world, 4)], [x, y]);
        prop_assert_eq!(value(poll(world.view(), (THIS,))), 1);
    }
}


proptest! {
    #[test]
    fn a_level_follows_its_flags(flags in 0_u32..32, window in 0_u32..4) {
        let mut world = World::new(Gear::Keyboard);
        let answered = set_cooperative_level(world.view(), (THIS, Hwnd(window), Flags(flags)));
        let missing = window == 3 && matches!(flags, 0x5 | 0x15 | 0x6 | 0x16 | 0xA);
        prop_assert_eq!(answered.is_err(), missing);
    }

    #[test]
    fn a_structure_of_an_unknown_size_is_not_written(size in 0_u32..64) {
        let mut world = World::new(Gear::Keyboard);
        world.put(OUT, size);
        let answered = value(get_capabilities(world.view(), (THIS, Va::new(OUT))));
        prop_assert!(answered == 0 || answered == DIERR_INVALIDPARAM);
        prop_assert_eq!(answered == 0, size == 24 || size == 44);
    }

    #[test]
    fn a_header_of_the_wrong_size_is_rejected(size in 0_u32..64) {
        prop_assume!(size != 24);
        let mut world = World::new(Gear::Mouse(Travel::default()));
        world.put(OUT, size);
        let answered = set_data_format(world.view(), (THIS, Va::new(OUT)));
        prop_assert_eq!(value(answered), DIERR_INVALIDPARAM);
    }

    #[test]
    fn a_table_number_is_bounded(number in 0_u32..4, mouse: bool) {
        let formats: Vec<Custom> = Vec::new();
        prop_assert!(custom_at(&formats, number).is_err());
        let gear = if mouse { Gear::Mouse(Travel::default()) } else { Gear::Keyboard };
        prop_assert_eq!(gear_kind(gear) == custom::Kind::Mouse, mouse);
        prop_assert!(shape(&formats, Device::NEW) == Ok(None));
    }
}
