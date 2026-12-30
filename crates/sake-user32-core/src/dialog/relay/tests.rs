//! ダイアログの項目へのメッセージ送りの性質の試験。

use kome::ThreadId;
use proptest::prelude::*;
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_geom::Rect;
use sake_host::screen::Screen;
use sake_kernel32_core::encoding::Encoding;
use sake_text::Wide;
use sake_winapi::args::{Hwnd, MessageNumber, Number};
use sake_winapi::portable::{MessageWparam, ProcedureLparam};
use sake_winapi::step::{Operation, Step};
use sake_winapi::word::Word;

use super::SendDlgItemMessageA;
use crate::cases::User32Case;
use crate::sending::calls::Sending;
use crate::sending::{ImeDefault, SendAsk};
use crate::stray::{ComboLists, ImeNumbers, Strays};
use crate::testing::thread_of;
use crate::window::{Family, Life, NewWindow};
use crate::windows::Windows;
use crate::wintext::Roles;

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

impl ImeDefault for Ansi {
    fn default_window(&self, _: Hwnd, _: ThreadId) -> Result<bool, User32Case> {
        Ok(false)
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 番号の子があればその子へ送り、無ければ何も頼まない。
    #[test]
    fn the_child_with_the_number_receives_the_message(count in 1_u32..5, asked in 0_u32..8, message in 0_u32..0x400) {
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
        let strays = Strays { combo: &Ansi, ime: &Ansi };
        let state = Sending { thread: thread_of(1), windows: &windows, roles: &Ansi, strays, ime: &Ansi };
        let args = (dialog, Number(asked), MessageNumber(message), MessageWparam(1), ProcedureLparam { value: 2, width: Word::Wide });
        let sent = match SendDlgItemMessageA::start(state, args).unwrap() {
            Step::Ask(SendAsk::Window { hwnd, letter, .. }, ()) => Some((hwnd, letter.message.0)),
            Step::Ask(..) | Step::Done(_) => None,
        };
        prop_assert_eq!(sent, hwnds.get(usize::try_from(asked).unwrap()).map(|&child| (child, message)));
    }
}
