//! モニターの問い合わせの性質。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_geom::Rect;
use sake_host::screen::Screen;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Flags, Hmonitor, Hwnd};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{PRIMARY, View, chosen_for, get_monitor_info_a, get_monitor_info_w, monitor_from_rect, monitor_from_window};
use crate::stray::{ComboLists, ImeNumbers, Strays};
use crate::testing::windows_of;
use crate::windows::Windows;

/// 開く一覧も IME のウィンドウも無い状態。
struct Nothing;

impl ComboLists for Nothing {
    fn combo_list(&self, _: Hwnd) -> bool {
        false
    }
}

impl ImeNumbers for Nothing {
    fn ime_window(&self, _: Hwnd) -> bool {
        false
    }
}

const AT: u32 = 0x0001_0000;
const OWN: Hwnd = Hwnd(2);
const WORK: Rect<i32> = Rect { left: 0, top: 0, right: 1024, bottom: 728 };

struct World {
    memory: BTreeMap<u32, u8>,
    windows: Windows,
}

impl World {
    /// `AT` から 128 バイトを 0xAA にし、初めに `words` を置く。
    fn new(words: &[u32]) -> Self {
        let mut memory: BTreeMap<u32, u8> = (AT..AT.wrapping_add(128)).map(|at| (at, 0xAA)).collect();
        for (byte, at) in words.iter().flat_map(|word| word.to_le_bytes()).zip(AT..) {
            memory.insert(at, byte);
        }
        Self { memory, windows: windows_of(&[(OWN, 1)]) }
    }

    fn state(&mut self) -> View<'_> {
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        let guest = Guest::new(&mut self.memory, process);
        View { screen: Screen::Xga, work: Some(WORK), windows: &self.windows, strays: Strays { combo: &Nothing, ime: &Nothing }, guest }
    }

    fn word(&self, offset: u32) -> u32 {
        let at = AT.wrapping_add(offset);
        u32::from_le_bytes([0, 1, 2, 3].map(|byte| self.memory.get(&at.wrapping_add(byte)).copied().unwrap_or(0)))
    }
}

fn value(answer: Result<Answer, Halt>) -> Option<u32> {
    answer.ok().map(|answer| answer.value)
}

proptest! {
    /// 旗 1・2 は見つからなくても画面、0 は見つかったときだけ、他の旗は無い。
    #[test]
    fn the_flags_decide_when_nothing_is_found(found in any::<bool>(), flags in prop_oneof![0u32..4, any::<u32>()]) {
        let expected = (flags <= 2).then_some(if found || flags != 0 { PRIMARY } else { 0 });
        prop_assert_eq!(chosen_for(found, flags), expected);
    }

    /// 受ける大きさ (40、A の 72、W の 104) にだけ書き、装置名つきの後ろは書かない。
    #[test]
    fn the_info_is_written_for_the_measured_sizes(size in prop_oneof![Just(40u32), Just(72), Just(104), 0u32..128], wide in any::<bool>()) {
        let mut world = World::new(&[size]);
        let args = (Hmonitor(PRIMARY), Va::new(AT));
        let answer = if wide { get_monitor_info_w(world.state(), args) } else { get_monitor_info_a(world.state(), args) };
        let named = if wide { 104 } else { 72 };
        let taken = size == 40 || size == named;
        prop_assert_eq!(value(answer), Some(u32::from(taken)));
        if taken {
            prop_assert_eq!((world.word(12), world.word(28), world.word(36)), (1024, 728, 1));
            if size == 40 {
                prop_assert_eq!(world.word(40), 0xAAAA_AAAA);
            }
        } else {
            prop_assert_eq!(world.word(4), 0xAAAA_AAAA);
        }
    }

    /// 矩形は画面と重なれば画面、重ならなければ旗が 0 のときだけ NULL。無い旗は NULL。
    #[test]
    fn a_window_or_rect_finds_the_screen_by_its_overlap(left in -3000i32..3000, top in -3000i32..3000, flags in 0u32..5) {
        let (right, bottom) = (left.saturating_add(10), top.saturating_add(10));
        let mut world = World::new(&[left, top, right, bottom].map(i32::cast_unsigned));
        let overlaps = right > 0 && bottom > 0 && left < 1024 && top < 768;
        let expected = match flags {
            0 => if overlaps { PRIMARY } else { 0 },
            1 | 2 => PRIMARY,
            _ => 0,
        };
        prop_assert_eq!(value(monitor_from_rect(world.state(), (Va::new(AT), Flags(flags)))), Some(expected));
        // 表の窓は (0,0)-(1,1) なので画面にある。
        let own = if flags <= 2 { PRIMARY } else { 0 };
        prop_assert_eq!(value(monitor_from_window(world.state(), (OWN, Flags(flags)))), Some(own));
    }
}

#[test]
fn another_monitor_and_an_unknown_window_answer_zero() {
    let mut world = World::new(&[40]);
    assert_eq!(value(get_monitor_info_a(world.state(), (Hmonitor(1), Va::new(AT)))), Some(0));
    assert_eq!(value(monitor_from_window(world.state(), (Hwnd(0x999), Flags(1)))), Some(0));
    assert_eq!(value(monitor_from_window(world.state(), (Hwnd(0), Flags(0)))), Some(0));
    assert_eq!(value(monitor_from_window(world.state(), (Hwnd(0), Flags(2)))), Some(PRIMARY));
}
