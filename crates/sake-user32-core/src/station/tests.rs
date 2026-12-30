//! ウィンドウステーションとデスクトップの関数の性質。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_kernel32_core::handles::{Handles, Session};
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, Handle, Index, ThreadNumber};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Handed, NAME, TYPE, View, get_process_window_station, get_thread_desktop, get_user_object_information_a, get_user_object_information_w};

/// スレッド 7 だけを持つプロセス。
struct Seven(Handles);

impl Session for Seven {
    fn handles(&mut self) -> &mut Handles {
        &mut self.0
    }

    fn has_thread(&self, id: u32) -> bool {
        id == 7
    }
}

const DATA: u32 = 0x0001_0000;
const NEEDED: u32 = 0x0002_0000;

struct World {
    memory: BTreeMap<u32, u8>,
    session: Seven,
    handed: Handed,
}

impl World {
    fn new() -> Self {
        let mut memory = BTreeMap::new();
        for at in (DATA..DATA.wrapping_add(64)).chain(NEEDED..NEEDED.wrapping_add(4)) {
            memory.insert(at, 0xAA);
        }
        Self { memory, session: Seven(Handles::default()), handed: Handed::default() }
    }

    fn state(&mut self) -> View<'_> {
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        let guest = Guest::new(&mut self.memory, process);
        View { session: &mut self.session, handed: &mut self.handed, guest }
    }

    fn bytes(&self, at: u32, len: usize) -> Vec<u8> {
        self.memory.range(at..).take(len).map(|(_, byte)| *byte).collect()
    }
}

fn value(answer: Result<Answer, Halt>) -> Option<u32> {
    answer.ok().map(|answer| answer.value)
}

proptest! {
    /// 文字列は入る入れ物にだけ書き、足りなければ何も書かない。どちらも大きさを書く。
    #[test]
    fn a_text_is_written_only_into_a_buffer_that_holds_it(length in 0u32..32, kind in prop::sample::select(vec![NAME, TYPE]), wide in any::<bool>()) {
        let mut world = World::new();
        let station = value(get_process_window_station(world.state(), ())).unwrap_or(0);
        let text = if kind == NAME { "WinSta0" } else { "WindowStation" };
        let bytes: Vec<u8> = if wide { text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect() } else { text.bytes().chain([0]).collect() };
        let args = (Handle(station), Index(kind), Va::new(DATA), DataLength(length), Va::new(NEEDED));
        let answer = if wide { get_user_object_information_w(world.state(), args) } else { get_user_object_information_a(world.state(), args) };
        let fits = usize::try_from(length).is_ok_and(|length| length >= bytes.len());
        prop_assert_eq!(value(answer), Some(u32::from(fits)));
        let written = world.bytes(DATA, bytes.len());
        if fits {
            prop_assert_eq!(written, bytes.clone());
        } else {
            prop_assert_eq!(written, vec![0xAA; bytes.len()]);
        }
        let wide_bytes = text.len().wrapping_add(1).wrapping_mul(2);
        let needed = if fits { bytes.len() } else { wide_bytes };
        prop_assert_eq!(world.bytes(NEEDED, 4), u32::try_from(needed).unwrap_or(0).to_le_bytes().to_vec());
    }
}

#[test]
fn each_object_keeps_one_handle() {
    let mut world = World::new();
    let station = value(get_process_window_station(world.state(), ()));
    let desktop = value(get_thread_desktop(world.state(), (ThreadNumber(7),)));
    assert_ne!(station, desktop);
    assert_eq!(value(get_process_window_station(world.state(), ())), station);
    assert_eq!(value(get_thread_desktop(world.state(), (ThreadNumber(7),))), desktop);
}

proptest! {
    /// 0 は NULL、プロセスのスレッドの番号は同じデスクトップ、他の番号は扱わない。
    #[test]
    fn only_a_thread_of_the_process_has_a_desktop(id in prop_oneof![Just(0u32), Just(7), any::<u32>()]) {
        let mut world = World::new();
        let answer = get_thread_desktop(world.state(), (ThreadNumber(id),));
        match id {
            0 => prop_assert_eq!(value(answer), Some(0)),
            7 => prop_assert!(value(answer).is_some_and(|handle| handle != 0)),
            _ => prop_assert!(matches!(answer, Err(Halt::Refused(_)))),
        }
    }
}
