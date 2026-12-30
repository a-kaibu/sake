//! ダイアログのキーの扱いの試験の、ダイアログ一つとその子。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId, ThreadId};
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_geom::Rect;
use sake_host::screen::Screen;
use sake_input_core::key::Vk;
use sake_kernel32_core::encoding::Encoding;
use sake_ordered::BTreeMap;
use sake_text::Wide;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::word::Word;

use crate::dialog::end::Session;
use crate::dialog::keyboard::Keyboard;
use crate::focus::Focused;
use crate::dialog::press::Pressing;
use crate::dialog::state::{Dialogs, Modal, Mode};
use crate::message::{Msg, TickCount};
use crate::stray::Handles;
use crate::testing::thread_of;
use crate::window::{Family, Life, NewWindow};
use crate::windows::Windows;
use crate::wintext::Roles;

/// ダイアログの番号。
pub(super) const DIALOG: Hwnd = Hwnd(2);
/// 子でないウィンドウの番号。
pub(super) const OTHER: Hwnd = Hwnd(4);

/// `at` 番目の子の番号。子の番号は `at` 。
pub(super) fn child(at: u32) -> Hwnd {
    Hwnd(at.saturating_add(10))
}

/// ダイアログと子 `count` 個と、子でないウィンドウ。
pub(super) struct Fake {
    pub(super) windows: Windows,
    pub(super) modal: Modal,
    pub(super) focus: Option<Hwnd>,
    /// 押しボタンの子と、その既定の印。
    pub(super) buttons: BTreeMap<Hwnd, bool>,
}

impl Fake {
    pub(super) fn new(count: u32) -> Self {
        let at = Rect { left: 0, top: 0, right: 1, bottom: 1 };
        let window = |family, children| NewWindow { atom: 0xC001, thread: thread_of(1), proc_addr: 0, style: 0x1000_0000, ex_style: 0, instance: 0, window: at, client: at, visible: true, text: Wide::default(), life: Life::Alive, family, children };
        let mut windows = Windows::default();
        let mut surfaces = WindowSurfaces::new(Screen::Xga);
        windows.open(&mut surfaces, DIALOG, window(Family::Top, (0..count).map(child).collect()));
        windows.open(&mut surfaces, OTHER, window(Family::Top, Vec::new()));
        for id in 0..count {
            windows.open(&mut surfaces, child(id), window(Family::Child { parent: DIALOG, id }, Vec::new()));
        }
        let modal = Modal { font: 0, units: (8, 16), def_id: 0, def_chosen: false, focus: None, ended: None, param: 0, owner: None, mode: Mode::Modal, wide: false, idle_told: false };
        Self { windows, modal, focus: None, buttons: BTreeMap::default() }
    }

    /// 番地 `at` に置いた MSG を読む借りる状態を作って、`body` を行う。
    pub(super) fn pressing<T>(&mut self, at: Va, message: Msg, body: impl FnOnce(Pressing<'_>) -> T) -> T {
        let bytes = message.to_bytes(Word::Narrow);
        let mut memory: BTreeMap<u32, u8> = (at.get()..).zip(bytes.iter().copied()).collect();
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        body(Pressing { guest: Guest::new(&mut memory, process), thread: thread_of(1), keyboard: self })
    }
}

/// `hwnd` への `message`。
pub(super) fn msg(hwnd: Hwnd, message: u32) -> Msg {
    Msg { hwnd: hwnd.0, message, wparam: 0, lparam: 0, time: TickCount::from_guest(0), pt: sake_geom::Point { x: 0, y: 0 } }
}

impl Handles for Fake {
    fn combo_list(&self, _: Hwnd) -> bool {
        false
    }

    fn ime_window(&self, _: Hwnd) -> bool {
        false
    }
}

impl Dialogs for Fake {
    fn modal(&self, hwnd: Hwnd) -> Option<&Modal> {
        (hwnd == DIALOG).then_some(&self.modal)
    }
}

impl Roles for Fake {
    fn encoding(&self, _: Hwnd) -> Option<Encoding> {
        Some(Encoding::Ansi)
    }

    fn tab(&self, _: Hwnd) -> bool {
        false
    }
}

impl Session for Fake {
    fn windows(&self) -> &Windows {
        &self.windows
    }

    fn modal_mut(&mut self, hwnd: Hwnd) -> Option<&mut Modal> {
        (hwnd == DIALOG).then_some(&mut self.modal)
    }

    fn active(&self) -> Option<Hwnd> {
        None
    }

    fn behind(&self) -> bool {
        false
    }

    fn front_first(&self) -> &[Hwnd] {
        &[]
    }

    fn holds_focus(&self, _: Hwnd) -> bool {
        false
    }
}

impl Focused for Fake {
    fn focus(&self, _: ThreadId) -> Option<Hwnd> {
        self.focus
    }
}

impl crate::dialog::show::Stage for Fake {
    fn guest(&self, _: Hwnd) -> bool {
        false
    }

    fn ime_host(&self) -> Option<Hwnd> {
        None
    }

    fn guest_class(&self, _: Hwnd) -> bool {
        false
    }

    fn push_default(&self, hwnd: Hwnd) -> Option<bool> {
        self.buttons.get(&hwnd).copied()
    }
}

impl Keyboard for Fake {
    fn down(&self, _: ThreadId, _: Vk) -> bool {
        false
    }

    fn plain_edit(&self, _: Hwnd) -> bool {
        false
    }

    fn blinks(&self, _: &Msg) -> bool {
        false
    }
}
