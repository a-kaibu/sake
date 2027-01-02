//! EndDialog の性質の試験。

use sake_winapi::encoding::Encoding;
use proptest::prelude::*;
use proptest::prelude::TestCaseError;
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_geom::Rect;
use sake_host::screen::Screen;
use sake_kernel32_core::codepage::CodePage;
use sake_text::Wide;
use sake_winapi::args::{FromArg, Hwnd};
use sake_winapi::portable::MessageLparam;
use sake_winapi::step::{MessageAnswer, Operation, Step};

use super::{Act, EndDialog, Ending, Session, release_owner};
use crate::dialog::state::{Dialogs, Modal, Mode};
use crate::stray::Handles;
use crate::testing::thread_of;
use crate::window::{Family, Life, NewWindow};
use crate::windows::Windows;

/// 持ち主を止めて開いた、隠れているか見えるモーダルのダイアログ一つ。
struct One {
    windows: Windows,
    modal: Modal,
    active: Option<Hwnd>,
}

impl Handles for One {
    fn combo_list(&self, _: Hwnd) -> bool {
        false
    }

    fn ime_window(&self, _: Hwnd) -> bool {
        false
    }
}

impl Dialogs for One {
    fn modal(&self, hwnd: Hwnd) -> Option<&Modal> {
        self.windows.contains_key(&hwnd).then_some(&self.modal)
    }
}

impl Session for One {
    fn windows(&self) -> &Windows {
        &self.windows
    }

    fn modal_mut(&mut self, _: Hwnd) -> Option<&mut Modal> {
        Some(&mut self.modal)
    }

    fn active(&self) -> Option<Hwnd> {
        self.active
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

    fn push_default(&self, _: Hwnd) -> Option<bool> {
        None
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 二度終えると値は二度目のもので、持ち主を動かすのは一度目だけ。見える活性のダイアログは持ち主へ活性を返す。
    #[test]
    fn ending_keeps_the_value_and_frees_the_owner_once(first: u32, second: u32, visible: bool) {
        let (dialog, owner) = (Hwnd(2), Hwnd(4));
        let at = Rect { left: 0, top: 0, right: 1, bottom: 1 };
        let mut windows = Windows::default();
        let mut surfaces = WindowSurfaces::new(Screen::Xga);
        let style = if visible { 0x1000_0000 } else { 0 };
        windows.open(&mut surfaces, dialog, NewWindow { atom: 0xC001, thread: thread_of(1), proc_addr: 0, style, ex_style: 0, instance: 0, window: at, client: at, visible, text: Wide::default(), life: Life::Alive, family: Family::Top, children: Vec::new() });
        let modal = Modal { font: 0, units: (8, 16), def_id: 0, def_chosen: false, focus: None, ended: None, owner: Some(owner), mode: Mode::Modal, encoding: Encoding::Ansi, idle_told: false };
        let mut session = One { windows, modal, active: Some(dialog) };
        let mut enables = Vec::new();
        for value in [first, second] {
            let ending = Ending { session: &mut session, code_page: CodePage::Western };
            // 見えないダイアログはフォーカスを持たず、持ち主へ活性を返さないので、止まらずに列を作る。
            let Step::Ask(sequence, _) = EndDialog::start(ending, (dialog, MessageLparam::from_arg(value))).unwrap() else {
                return Err(TestCaseError::fail("列を頼まない"));
            };
            enables.push(sequence.acts.contains(&Act::Undisable(owner)));
            prop_assert_eq!(sequence.acts.contains(&Act::Activate(owner)), visible && enables.len() == 1);
        }
        prop_assert_eq!(session.modal.ended, Some(MessageAnswer(MessageLparam::from_arg(second).0).halves()));
        prop_assert_eq!(enables, vec![true, false]);
    }

    /// 持ち主を返すのはプロパティシートの輪の持ち主のあるものだけで、一度だけ。活性を返すのは見えて活性のときだけ。
    #[test]
    fn releasing_frees_the_owner_of_a_sheet_once(visible: bool, active: bool, sheet: bool) {
        let (dialog, owner) = (Hwnd(2), Hwnd(4));
        let at = Rect { left: 0, top: 0, right: 1, bottom: 1 };
        let mut windows = Windows::default();
        let mut surfaces = WindowSurfaces::new(Screen::Xga);
        let style = if visible { 0x1000_0000 } else { 0 };
        windows.open(&mut surfaces, dialog, NewWindow { atom: 0xC001, thread: thread_of(1), proc_addr: 0, style, ex_style: 0, instance: 0, window: at, client: at, visible, text: Wide::default(), life: Life::Alive, family: Family::Top, children: Vec::new() });
        let mode = if sheet { Mode::Sheet } else { Mode::Modal };
        let modal = Modal { font: 0, units: (8, 16), def_id: 0, def_chosen: false, focus: None, ended: None, owner: Some(owner), mode, encoding: Encoding::Ansi, idle_told: false };
        let mut session = One { windows, modal, active: active.then_some(dialog) };
        let first = release_owner(&mut session, dialog);
        prop_assert_eq!(first.is_some(), sheet);
        if let Some(returned) = first {
            let acts = returned?;
            prop_assert!(acts.contains(&Act::Undisable(owner)));
            prop_assert_eq!(acts.contains(&Act::Activate(owner)), visible && active);
        }
        prop_assert!(release_owner(&mut session, dialog).is_none());
    }
}
