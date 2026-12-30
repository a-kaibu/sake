//! ウィンドウを尋ねる関数の性質。

use proptest::prelude::*;
use sake_host::screen::Screen;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::encoding::Encoding;
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, Hwnd, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Facts, NotSibling, View, get_class_name_a, get_class_name_w, get_window, is_window_enabled, map_window_points, sibling};
use crate::testing::{guest_of, memory_at, no_strays, windows_in};
use crate::window::Family;
use crate::windows::Windows;

/// 全てのクラスが ANSI の `Name` で、最上位は `TOP` だけ。
pub(super) struct Known {
    pub(super) wide: bool,
}

impl Facts for Known {
    fn class(&self, _: u16) -> Option<(&[u8], Encoding)> {
        Some((b"Name", if self.wide { Encoding::Wide } else { Encoding::Ansi }))
    }

    fn encoding(&self, _: Hwnd) -> Option<Encoding> {
        None
    }

    fn combo_list_window(&self, _: Hwnd) -> bool {
        false
    }

    fn listing(&self) -> Vec<Hwnd> {
        vec![TOP]
    }

    fn active(&self) -> Option<Hwnd> {
        Some(TOP)
    }
}

pub(super) const AT: u32 = 0x0001_0000;
pub(super) const TOP: Hwnd = Hwnd(2);
const FIRST: Hwnd = Hwnd(4);
const SECOND: Hwnd = Hwnd(6);

pub(super) struct World {
    memory: BTreeMap<u32, u8>,
    windows: Windows,
    facts: Known,
}

impl World {
    /// `AT` から 128 バイトを 0xAA にし、初めに `words` を置く。`TOP` は子が二つ。
    pub(super) fn new(words: &[u32], wide: bool) -> Self {
        let memory = memory_at(AT, words);
        let child = |id| Family::Child { parent: TOP, id };
        let windows = windows_in([(TOP, 1, Family::Top, vec![FIRST, SECOND]), (FIRST, 1, child(1), Vec::new()), (SECOND, 1, child(2), Vec::new())]);
        Self { memory, windows, facts: Known { wide } }
    }

    pub(super) fn state(&mut self) -> View<'_> {
        let guest = guest_of(&mut self.memory);
        let strays = no_strays();
        View { windows: &self.windows, strays, facts: &self.facts, screen: Screen::Xga, padded: Ok(true), code_page: CodePage::Western, guest }
    }

    pub(super) fn byte(&self, offset: u32) -> u8 {
        self.memory.get(&AT.wrapping_add(offset)).copied().unwrap_or(0)
    }

    pub(super) fn word(&self, offset: u32) -> u32 {
        u32::from_le_bytes([0, 1, 2, 3].map(|byte| self.byte(offset.wrapping_add(byte))))
    }
}

pub(super) fn value(answer: Result<Answer, Halt>) -> Option<u32> {
    answer.ok().map(|answer| answer.value)
}

#[test]
fn sibling_steps_follow_the_child_order() {
    let children = [Hwnd(10), Hwnd(11), Hwnd(12)];
    assert_eq!(sibling(&children, Hwnd(10), 2), Ok(Some(Hwnd(11))));
    assert_eq!(sibling(&children, Hwnd(12), 2), Ok(None));
    assert_eq!(sibling(&children, Hwnd(10), 3), Ok(None));
    assert_eq!(sibling(&children, Hwnd(12), 3), Ok(Some(Hwnd(11))));
    assert_eq!(sibling(&children, Hwnd(11), 0), Ok(Some(Hwnd(10))));
    assert_eq!(sibling(&children, Hwnd(11), 1), Ok(Some(Hwnd(12))));
    assert_eq!(sibling(&children, Hwnd(99), 2), Err(NotSibling));
    assert_eq!(sibling(&children, Hwnd(10), 5), Err(NotSibling));
}

proptest! {
    /// 子と兄弟と持ち主は木のとおりで、無いウィンドウは 0。
    #[test]
    fn get_window_walks_the_tree(cmd in 0u32..6) {
        let mut world = World::new(&[], false);
        let child = [FIRST.0, SECOND.0, SECOND.0, 0, 0, 0];
        let top = [TOP.0, TOP.0, 0, 0, 0, FIRST.0];
        let at = sake_num::host_len(cmd);
        prop_assert_eq!(value(get_window(world.state(), (FIRST, Number(cmd)))), child.get(at).copied());
        prop_assert_eq!(value(get_window(world.state(), (TOP, Number(cmd)))), top.get(at).copied());
        prop_assert_eq!(value(get_window(world.state(), (Hwnd(0x999), Number(cmd)))), Some(0));
    }

    /// 表のウィンドウは WS_DISABLED が無いので真、無いウィンドウは偽。
    #[test]
    fn enabled_follows_the_style(hwnd in prop_oneof![Just(TOP.0), Just(FIRST.0), 0x100u32..0x200]) {
        let mut world = World::new(&[], false);
        let expected = u32::from(hwnd == TOP.0 || hwnd == FIRST.0);
        prop_assert_eq!(value(is_window_enabled(world.state(), (Hwnd(hwnd),))), Some(expected));
    }

    /// 名前は大きさ -1 まで写して 0 で終える。W 版は UTF-16。
    #[test]
    fn class_names_are_cut_to_the_buffer(size in 1u32..10, wide in any::<bool>()) {
        let mut world = World::new(&[], wide);
        let args = (TOP, Va::new(AT), DataLength(size));
        let answer = if wide { get_class_name_w(world.state(), args) } else { get_class_name_a(world.state(), args) };
        let count = size.saturating_sub(1).min(4);
        prop_assert_eq!(value(answer), Some(count));
        let width = if wide { 2 } else { 1 };
        prop_assert_eq!(world.byte(count.saturating_mul(width)), 0);
        prop_assert_eq!(world.byte(count.saturating_add(1).saturating_mul(width)), 0xAA);
        if count > 0 {
            prop_assert_eq!(world.byte(0), b'N');
        }
    }

    /// デスクトップから同じ所のウィンドウへの移動は、差だけ点を動かす。
    #[test]
    fn mapped_points_move_between_clients(x in any::<i32>(), y in any::<i32>()) {
        let mut world = World::new(&[x.cast_unsigned(), y.cast_unsigned()], false);
        let from_screen = map_window_points(world.state(), (Hwnd(0), TOP, Va::new(AT), DataLength(1)));
        // 表のウィンドウのクライアントは (0, 0) にある。
        prop_assert_eq!(value(from_screen), Some(0));
        prop_assert_eq!((world.word(0), world.word(4)), (x.cast_unsigned(), y.cast_unsigned()));
        prop_assert_eq!(value(map_window_points(world.state(), (Hwnd(0x999), TOP, Va::new(AT), DataLength(1)))), Some(0));
    }
}
