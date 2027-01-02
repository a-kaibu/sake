use super::{Changing, changing_sizes};
use super::{act, Act, Asked, Capture, Facts, Menus, NcFrame};
use sake_winapi::args::Hwnd;

struct Any {
    menus: bool,
    painted: bool,
    parent: Option<u32>,
    held: bool,
}

impl Facts for Any {
    fn menus(&self) -> Menus {
        if self.menus { Menus::Undrawn } else { Menus::Drawn }
    }
    fn nc_frame(&self) -> NcFrame {
        if self.painted { NcFrame::Painted } else { NcFrame::Bare }
    }
    fn parent(&self) -> Option<Hwnd> {
        self.parent.map(Hwnd)
    }
    fn capture(&self) -> Capture {
        if self.held { Capture::Held } else { Capture::Free }
    }
}

/// 親へ送るのは、親があるときの、その親だけ。WM_USER 以上は何もしない。
#[kani::proof]
fn user_default_proc_act() {
    let asked = Asked { message: kani::any(), wparam: kani::any(), lparam: kani::any() };
    let facts = Any { menus: kani::any(), painted: kani::any(), parent: kani::any(), held: kani::any() };
    match act(asked, &facts) {
        Ok(Act::AskParent(parent)) => assert!(facts.parent == Some(parent.0)),
        Ok(answer) if asked.message >= 0x400 => assert!(answer == Act::Nothing),
        Ok(_) => {}
        Err(_) => assert!(asked.message < 0x400),
    }
}

/// WM_WINDOWPOSCHANGING の既定の処理: SWP_NOSIZE なら送らず、無ければ重なるウィンドウにだけ送る。任意の旗と様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_changing_sizes() {
    let flags: u32 = kani::any();
    let style: u32 = kani::any();
    let expected = flags & 1 == 0 && style & 0xC000_0000 == 0;
    assert_eq!(changing_sizes(Changing { flags, style }), expected);
}
