use super::{act, ignored, Act, Alt, Asked, Capture, Facts, Menus, NcFrame, Owner};
use crate::cases::User32Case;
use core::cell::Cell;
use proptest::prelude::*;
use sake_winapi::args::Hwnd;

/// 決まった答えを返し、問われた回数を数える事実。
#[derive(Debug)]
struct Model {
    menus: Menus,
    frame: NcFrame,
    parent: Option<Hwnd>,
    capture: Capture,
    asked: Cell<u32>,
}

impl Model {
    fn count<T>(&self, answer: T) -> T {
        self.asked.set(self.asked.get().saturating_add(1));
        answer
    }
}

impl Facts for Model {
    fn menus(&self) -> Menus {
        self.count(self.menus)
    }
    fn nc_frame(&self) -> NcFrame {
        self.count(self.frame)
    }
    fn parent(&self) -> Option<Hwnd> {
        self.count(self.parent)
    }
    fn capture(&self) -> Capture {
        self.count(self.capture)
    }
}

fn model() -> impl Strategy<Value = Model> {
    (any::<bool>(), any::<bool>(), proptest::option::of(1_u32..9), any::<bool>()).prop_map(|(undrawn, painted, parent, held)| Model {
        menus: if undrawn { Menus::Undrawn } else { Menus::Drawn },
        frame: if painted { NcFrame::Painted } else { NcFrame::Bare },
        parent: parent.map(Hwnd),
        capture: if held { Capture::Held } else { Capture::Free },
        asked: Cell::new(0),
    })
}

/// 引数にも事実にもよらないメッセージと、その既定の処理 (番号は winuser.h)。
const FIXED: [(u32, Act); 34] = [
    (0x000C, Act::SetText),
    (0x000D, Act::GetText),
    (0x000E, Act::TextLength),
    (0x000F, Act::Paint),
    (0x0010, Act::Close),
    (0x0013, Act::Agree),
    (0x0014, Act::Erase),
    (0x0020, Act::SetCursor),
    (0x0046, Act::PosChanging),
    (0x0047, Act::PosChanged),
    (0x007D, Act::StyleChanged),
    (0x007F, Act::GetIcon),
    (0x0080, Act::SetIcon),
    (0x0081, Act::CreateTitle),
    (0x0083, Act::NcCalcSize),
    (0x0084, Act::HitTest),
    (0x0086, Act::NcActivate),
    (0x0088, Act::SyncPaint),
    (0x0092, Act::MenuItemDrawn),
    (0x0093, Act::InitMenu),
    (0x0094, Act::MeasureMenuItem),
    (0x0112, Act::SystemCommand),
    (0x0127, Act::ChangeUiState),
    (0x0128, Act::UpdateUiState),
    (0x0129, Act::QueryUiState),
    (0x0132, Act::ColorBrush),
    (0x0133, Act::ColorBrush),
    (0x0134, Act::ColorBrush),
    (0x0135, Act::ColorBrush),
    (0x0136, Act::ColorBrush),
    (0x0137, Act::ColorBrush),
    (0x0138, Act::ColorBrush),
    (0x0205, Act::ContextMenu),
    (0x0281, Act::ImeSetContext),
];

proptest! {
    #[test]
    fn fixed_messages_ask_nothing(index in 0..FIXED.len(), wparam in any::<u32>(), lparam in any::<u32>(), facts in model()) {
        let Some(&(message, wanted)) = FIXED.get(index) else { return Ok(()) };
        prop_assert_eq!(act(Asked { message, wparam, lparam }, &facts), Ok(wanted));
        prop_assert_eq!(facts.asked.get(), 0);
        // WM_RBUTTONUP はマウスのメッセージの範囲の中で、先に WM_CONTEXTMENU を送る。
        prop_assert_eq!(ignored(message), message == 0x0205);
    }

    #[test]
    fn user_messages_do_nothing(message in 0x0400_u32.., wparam in any::<u32>(), lparam in any::<u32>(), facts in model()) {
        prop_assert_eq!(act(Asked { message, wparam, lparam }, &facts), Ok(Act::Nothing));
        prop_assert_eq!(facts.asked.get(), 0);
    }

    #[test]
    fn ignored_messages_are_never_refused_without_a_capture(message in 0_u32..0x400, facts in model()) {
        let answer = act(Asked { message, wparam: 0, lparam: 0 }, &facts);
        let refused_by_capture = message == 0x001F && facts.capture == Capture::Held;
        if ignored(message) && !refused_by_capture && ![0x007B, 0x0085, 0x0205].contains(&message) {
            prop_assert_eq!(answer, Ok(Act::Nothing));
        }
    }

    #[test]
    fn a_child_asks_its_parent_about_a_click(lparam in any::<u32>(), facts in model()) {
        let answer = act(Asked { message: 0x0021, wparam: 0, lparam }, &facts);
        let wanted = match facts.parent {
            Some(parent) => Ok(Act::AskParent(parent)),
            None if lparam % 0x1_0000 == 1 => Ok(Act::ActivateOnClick),
            None => Err(User32Case::MouseActivateOffClient),
        };
        prop_assert_eq!(answer, wanted);
    }

    #[test]
    fn a_context_menu_goes_to_the_parent(facts in model()) {
        let answer = act(Asked { message: 0x007B, wparam: 0, lparam: 0 }, &facts);
        prop_assert_eq!(answer, Ok(match facts.parent {
            Some(parent) => Act::AskParent(parent),
            None => Act::Nothing,
        }));
    }

    #[test]
    fn the_menu_bar_takes_its_clicks_and_moves(wparam in 0_u32..8, facts in model()) {
        let press = act(Asked { message: 0x00A1, wparam, lparam: 0 }, &facts);
        prop_assert_eq!(press, if wparam == 5 { Ok(Act::MenuBarPressed) } else { Err(User32Case::OtherLowMessage) });
        let moved = act(Asked { message: 0x00A0, wparam, lparam: 0 }, &facts);
        let quiet = wparam == 5 && facts.menus == Menus::Undrawn;
        prop_assert_eq!(moved, if quiet { Ok(Act::Nothing) } else { Err(User32Case::OtherLowMessage) });
    }
}

#[test]
fn arguments_choose_between_handling_and_nothing() {
    let facts = Model { menus: Menus::Drawn, frame: NcFrame::Bare, parent: None, capture: Capture::Held, asked: Cell::new(0) };
    let of = |message, wparam, lparam| act(Asked { message, wparam, lparam }, &facts);
    assert_eq!(of(0x0018, 1, 1), Ok(Act::OwnerShown(Owner::Closing)));
    assert_eq!(of(0x0018, 1, 3), Ok(Act::OwnerShown(Owner::Opening)));
    assert_eq!(of(0x0018, 1, 0), Ok(Act::Nothing));
    assert_eq!(of(0x0006, 0x0001_0000, 0), Ok(Act::Nothing));
    assert_eq!(of(0x0006, 2, 0), Ok(Act::Activated));
    assert_eq!(of(0x0104, 0x12, 0), Ok(Act::AltKey(Alt::Pressed)));
    assert_eq!(of(0x0105, 0x12, 0), Ok(Act::AltKey(Alt::Released)));
    assert_eq!(of(0x0104, 0x41, 0), Err(User32Case::OtherLowMessage));
    assert_eq!(of(0x0055, 0, 3), Ok(Act::NotifyFormat));
    assert_eq!(of(0x0055, 0, 1), Err(User32Case::OtherLowMessage));
    assert_eq!(of(0x0318, 0, 4), Ok(Act::Nothing));
    assert_eq!(of(0x0318, 0, 2), Err(User32Case::OtherLowMessage));
    assert_eq!(of(0x001F, 0, 0), Err(User32Case::CancelModeWithCapture));
    assert_eq!(of(0x0085, 1, 0), Ok(Act::Nothing));
}
