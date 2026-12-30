//! ダイアログの項目の文字列の性質の試験。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_geom::Rect;
use sake_host::screen::Screen;
use sake_kernel32_core::encoding::Encoding;
use sake_ordered::BTreeMap;
use sake_text::Wide;
use sake_winapi::args::{Hwnd, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Operation, Step};

use super::{Cleared, SetDlgItemTextA};
use crate::stray::{ComboLists, ImeNumbers, Strays};
use crate::testing::thread_of;
use crate::window::{Family, Life, NewWindow};
use crate::windows::Windows;
use crate::wintext::calls::Titles;
use crate::wintext::{Roles, TitleAsk, WM_SETTEXT};

struct Ansi;

impl Roles for Ansi {
    fn encoding(&self, _: Hwnd) -> Option<Encoding> {
        Some(Encoding::Ansi)
    }

    fn tab(&self, _: Hwnd) -> bool {
        false
    }
}

impl ComboLists for Ansi {
    fn combo_list(&self, _: Hwnd) -> bool {
        false
    }
}

impl ImeNumbers for Ansi {
    fn ime_window(&self, _: Hwnd) -> bool {
        false
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 番号の子があればその子へ WM_SETTEXT を、無ければ何も頼まない。
    #[test]
    fn the_child_with_the_number_is_the_one_asked(count in 1_u32..5, asked in 0_u32..8) {
        let dialog = Hwnd(2);
        let at = Rect { left: 0, top: 0, right: 1, bottom: 1 };
        let hwnds: Vec<Hwnd> = (0..count).map(|at| Hwnd(at.saturating_add(10))).collect();
        let window = |family, children| NewWindow { atom: 0xC001, thread: thread_of(1), proc_addr: 0, style: 0, ex_style: 0, instance: 0, window: at, client: at, visible: false, text: Wide::default(), life: Life::Alive, family, children };
        let mut windows = Windows::default();
        let mut surfaces = WindowSurfaces::new(Screen::Xga);
        windows.open(&mut surfaces, dialog, window(Family::Top, hwnds.clone()));
        for (&hwnd, id) in hwnds.iter().zip(0..) {
            windows.open(&mut surfaces, hwnd, window(Family::Child { parent: dialog, id }, Vec::new()));
        }
        let mut memory = BTreeMap::new();
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        let strays = Strays { combo: &Ansi, ime: &Ansi };
        let state = Titles { guest: Guest::new(&mut memory, process), thread: thread_of(1), windows: &windows, roles: &Ansi, strays };
        let turn = SetDlgItemTextA::start(state, (dialog, Number(asked), Va::new(0x1000))).unwrap();
        let sent = match turn {
            Step::Ask(Cleared(TitleAsk::Send { hwnd, message, lparam, .. }), ()) => Some((hwnd, message, lparam)),
            Step::Ask(..) | Step::Done(_) => None,
        };
        prop_assert_eq!(sent, hwnds.get(usize::try_from(asked).unwrap()).map(|&child| (child, WM_SETTEXT, 0x1000)));
    }
}
