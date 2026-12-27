//! 追跡のすることのうち、持ち主の窓が受けるもの (Windows 実機の記録 `record.txt`)。

use sake_num::{Absent, OrAbsent};
use super::{Chosen, Effect};

/// WM_COMMAND。
const WM_COMMAND: u32 = 0x0111;
/// WM_SYSCOMMAND。
const WM_SYSCOMMAND: u32 = 0x0112;
/// WM_INITMENU。
const WM_INITMENU: u32 = 0x0116;
/// WM_INITMENUPOPUP。
const WM_INITMENUPOPUP: u32 = 0x0117;
/// WM_MENUSELECT。
const WM_MENUSELECT: u32 = 0x011F;
/// WM_MENUCHAR。
const WM_MENUCHAR: u32 = 0x0120;
/// WM_UNINITMENUPOPUP。
const WM_UNINITMENUPOPUP: u32 = 0x0125;
/// WM_ENTERMENULOOP。
const WM_ENTERMENULOOP: u32 = 0x0211;
/// WM_EXITMENULOOP。
const WM_EXITMENULOOP: u32 = 0x0212;
/// WM_CAPTURECHANGED。
const WM_CAPTURECHANGED: u32 = 0x0215;
/// WM_UNINITMENUPOPUP の lParam の、システムメニューの印 (上位の語の MF_SYSMENU)。
const UNINIT_SYSTEM: u32 = 0x2000_0000;

/// 持ち主の窓へのメッセージ一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Told {
    /// 番号。
    pub message: u32,
    /// wParam。
    pub wparam: u32,
    /// lParam。
    pub lparam: u32,
}

impl Effect {
    /// 持ち主の窓へ送るメッセージ。ウィンドウを見せる・消す・追跡の中で済ませることは `None`。
    #[must_use]
    pub fn told(self) -> Option<Told> {
        let (message, wparam, lparam) = match self {
            Self::EnterLoop { popup } => (WM_ENTERMENULOOP, u32::from(popup), 0),
            Self::ExitLoop { popup } => (WM_EXITMENULOOP, u32::from(popup), 0),
            Self::ReleaseCapture => (WM_CAPTURECHANGED, 0, 0),
            Self::InitMenu(menu) => (WM_INITMENU, menu.0, 0),
            Self::InitPopup { menu, position, system } => (WM_INITMENUPOPUP, menu.0, (u32::from(system) << 16) | (position & 0xFFFF)),
            Self::Uninit { menu, system } => (WM_UNINITMENUPOPUP, menu.0, if system { UNINIT_SYSTEM } else { 0 }),
            Self::Select { param, menu } => (WM_MENUSELECT, param, menu.map(|menu| menu.0).absent(Absent::Unset, 0)),
            Self::MenuChar { param, menu } => (WM_MENUCHAR, param, menu.0),
            Self::Show(_) | Self::Hide(_) | Self::SelectFirst | Self::Finish(_) | Self::Replay => return None,
        };
        Some(Told { message, wparam, lparam })
    }
}

/// 追跡の始まり方のうち、終わりの知らせ方が違うもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tracked {
    /// メニューの行。
    Bar,
    /// TPM_RETURNCMD の無い TrackPopupMenu。
    Popup,
    /// TPM_RETURNCMD のある TrackPopupMenu。
    PopupReturning,
}

/// 追跡の終わりに返すものと、投函するもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Finished {
    /// TrackPopupMenu の戻り値 (メニューの行の追跡には無い)。
    pub result: Option<u32>,
    /// 持ち主の窓へ投函するメッセージ。
    pub post: Option<Told>,
}

/// 追跡 `tracked` が `chosen` を実行して終わるときに知らせること。TPM_RETURNCMD が無ければ、TrackPopupMenu は選んでも
/// 取り消しても 1 を返す。
#[must_use]
pub fn finished(tracked: Tracked, chosen: Option<Chosen>) -> Finished {
    let posted = chosen.map(|Chosen { id, system }| Told { message: if system { WM_SYSCOMMAND } else { WM_COMMAND }, wparam: id, lparam: 0 });
    match tracked {
        Tracked::Bar => Finished { result: None, post: posted },
        Tracked::Popup => Finished { result: Some(1), post: posted },
        Tracked::PopupReturning => Finished { result: Some(chosen.map(|chosen| chosen.id).absent(Absent::Unset, 0)), post: None },
    }
}
