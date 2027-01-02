//! DefWindowProcA・DefWindowProcW がメッセージごとに何をするかの判断。枠の無いポップアップの既定の処理は
//! Windows 実機の guest/window.golden・guest/input.golden で測った。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use crate::cases::User32Case;
use crate::keys::VK_MENU;
use crate::showowned::{SW_PARENTCLOSING, SW_PARENTOPENING};
use crate::wm::{
    WM_ACTIVATE, WM_CANCELMODE, WM_CHANGEUISTATE, WM_CLOSE, WM_CONTEXTMENU, WM_CTLCOLORBTN, WM_CTLCOLORDLG, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORMSGBOX, WM_CTLCOLORSCROLLBAR,
    WM_CTLCOLORSTATIC, WM_ERASEBKGND, WM_GETICON, WM_GETTEXT, WM_GETTEXTLENGTH, WM_IME_SETCONTEXT, WM_MOUSEACTIVATE, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCCREATE, WM_NCHITTEST, WM_NCLBUTTONDBLCLK,
    WM_NCLBUTTONDOWN, WM_NCMOUSEMOVE, WM_NCPAINT, WM_NOTIFYFORMAT, WM_PAINT, WM_PRINTCLIENT, WM_QUERYOPEN, WM_QUERYUISTATE, WM_RBUTTONUP, WM_SETCURSOR, WM_SETICON, WM_SETTEXT, WM_SHOWWINDOW,
    WM_STYLECHANGED, WM_SYNCPAINT, WM_SYSCOMMAND, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_UAHDRAWMENUITEM, WM_UAHINITMENU, WM_UAHMEASUREMENUITEM, WM_UPDATEUISTATE, WM_USER, WM_WINDOWPOSCHANGED,
    WM_WINDOWPOSCHANGING,
};
use sake_winapi::args::Hwnd;

mod ignored;

pub use ignored::ignored;

/// WM_NOTIFYFORMAT が問う lParam。
pub const NF_QUERY: u32 = 3;
/// WM_PRINTCLIENT の lParam。
pub const PRF_CLIENT: u32 = 4;
/// メニューの行の当たり。
pub const HTMENU: u32 = 5;
/// クライアントの当たり。
const HTCLIENT: u32 = 1;
/// WM_ACTIVATE の wParam の下の語 (WA_INACTIVE でなければ 0 でない)。
const ACTIVATION: u32 = 0xFFFF;

/// 既定の処理に渡されたメッセージ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// メッセージの番号。
    pub message: u32,
    /// wParam。
    pub wparam: u32,
    /// lParam。
    pub lparam: u32,
}

/// メニューの絵を描くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menus {
    /// 絵を描かずに開く。
    Undrawn,
    /// 絵を描く。
    Drawn,
}

/// 枠の WM_NCPAINT を既定の処理が描くウィンドウか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NcFrame {
    /// 描く。
    Painted,
    /// 描くものが無い。
    Bare,
}

/// マウスを捕まえているウィンドウがあるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capture {
    /// ある。
    Held,
    /// 無い。
    Free,
}

/// 判断がメッセージの外で問うもの。問うのは答えがそれで分かれるメッセージのときだけ。
pub trait Facts {
    /// メニューの絵を描くか。
    fn menus(&self) -> Menus;
    /// 枠を描くか。
    fn nc_frame(&self) -> NcFrame;
    /// 親。
    fn parent(&self) -> Option<Hwnd>;
    /// 捕まえ。
    fn capture(&self) -> Capture;
}

/// WM_SHOWWINDOW が持ち主の開け閉めを知らせる向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// 持ち主が閉じる (SW_PARENTCLOSING)。
    Closing,
    /// 持ち主が開く (SW_PARENTOPENING)。
    Opening,
}

/// Alt の押し離し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alt {
    /// 押した。
    Pressed,
    /// 離した。
    Released,
}

/// 既定の処理がすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// 何もせず 0。
    Nothing,
    /// TRUE を答える。
    Agree,
    /// MA_ACTIVATE を答える。
    ActivateOnClick,
    /// 親へそのまま送り、親の答えを答える。
    AskParent(Hwnd),
    /// CREATESTRUCT の題名を覚える。
    CreateTitle,
    /// 題名を替える。
    SetText,
    /// 持ち主の開け閉めに合わせる。
    OwnerShown(Owner),
    /// 壊し始める。
    Close,
    /// システムの命令。
    SystemCommand,
    /// Alt を覚えるか、SC_KEYMENU を送る。
    AltKey(Alt),
    /// SC_MOUSEMENU を送る。
    MenuBarPressed,
    /// WM_WINDOWPOSCHANGED の処理。
    PosChanged,
    /// WM_WINDOWPOSCHANGING の処理。
    PosChanging,
    /// 題名の欄とメニューの行の活性の描き替え。
    NcActivate,
    /// 枠を描く。
    NcPaint,
    /// 活性になったウィンドウへ焦点を移す。
    Activated,
    /// WM_SYNCPAINT の処理。
    SyncPaint,
    /// IME の状態の窓の知らせを送る。
    ImeSetContext,
    /// 色を設定してブラシを答える。
    ColorBrush,
    /// クライアントを消す。
    Erase,
    /// 描き直しを済ませる。
    Paint,
    /// 当たりを調べる。
    HitTest,
    /// クライアントの長方形を求める。
    NcCalcSize,
    /// 様式が変わった後の処理。
    StyleChanged,
    /// ウィンドウの文字種を答える。
    NotifyFormat,
    /// UI の状態を答える。
    QueryUiState,
    /// UI の状態を替える頼みを配る。
    ChangeUiState,
    /// UI の状態を書き換える。
    UpdateUiState,
    /// WM_UAHINITMENU の処理。
    InitMenu,
    /// メニューの項目を計る。
    MeasureMenuItem,
    /// メニューの項目を描く知らせ。
    MenuItemDrawn,
    /// 題名を渡す。
    GetText,
    /// 題名の長さを答える。
    TextLength,
    /// アイコンを答える。
    GetIcon,
    /// アイコンを替える。
    SetIcon,
    /// カーソルを決める。
    SetCursor,
    /// 右ボタンを離した後の WM_CONTEXTMENU。
    ContextMenu,
}

/// `asked` の既定の処理。扱わない使い方は名前を付けて返す。
///
/// # Errors
///
/// クライアントの外の当たりの親の無い WM_MOUSEACTIVATE、捕まえている間の WM_CANCELMODE、測っていない WM_USER より下のメッセージ。
pub fn act(asked: Asked, facts: &impl Facts) -> Result<Act, User32Case> {
    let Asked { message, wparam, lparam } = asked;
    let act = match message {
        WM_NCCREATE => Act::CreateTitle,
        WM_SETTEXT => Act::SetText,
        WM_SHOWWINDOW if lparam == SW_PARENTCLOSING => Act::OwnerShown(Owner::Closing),
        WM_SHOWWINDOW if lparam == SW_PARENTOPENING => Act::OwnerShown(Owner::Opening),
        WM_CLOSE => Act::Close,
        WM_SYSCOMMAND => Act::SystemCommand,
        // Alt を押して離すと SC_KEYMENU を送る。押した方を DefWindowProc に渡さなければ送らない (guest/menubar.golden)。
        WM_SYSKEYDOWN if wparam == u32::from(VK_MENU.0) => Act::AltKey(Alt::Pressed),
        WM_SYSKEYUP if wparam == u32::from(VK_MENU.0) => Act::AltKey(Alt::Released),
        // メニューの行の上の動きは、指した項目を描き替えるだけでメッセージを出さない (guest/menubar.golden の bar.hover)。
        WM_NCMOUSEMOVE if wparam == HTMENU && facts.menus() == Menus::Undrawn => Act::Nothing,
        // メニューの行を押すと、押した点を持つ SC_MOUSEMENU を送る (guest/menubar.golden)。
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if wparam == HTMENU => Act::MenuBarPressed,
        WM_WINDOWPOSCHANGED => Act::PosChanged,
        WM_WINDOWPOSCHANGING => Act::PosChanging,
        WM_QUERYOPEN => Act::Agree,
        WM_NCACTIVATE => Act::NcActivate,
        WM_NCPAINT if facts.nc_frame() == NcFrame::Painted => Act::NcPaint,
        WM_ACTIVATE if wparam & ACTIVATION != 0 => Act::Activated,
        WM_SYNCPAINT => Act::SyncPaint,
        WM_IME_SETCONTEXT => Act::ImeSetContext,
        WM_CTLCOLORMSGBOX | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN | WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLORSCROLLBAR => Act::ColorBrush,
        WM_ERASEBKGND => Act::Erase,
        WM_PAINT => Act::Paint,
        WM_NCHITTEST => Act::HitTest,
        WM_NCCALCSIZE => Act::NcCalcSize,
        WM_STYLECHANGED => Act::StyleChanged,
        // ウィンドウの文字種の知らせを受ける。コモンコントロールが作られるときに親へ問う (guest/qlieconf.golden)。
        WM_NOTIFYFORMAT if lparam == NF_QUERY => Act::NotifyFormat,
        WM_QUERYUISTATE => Act::QueryUiState,
        WM_CHANGEUISTATE => Act::ChangeUiState,
        WM_UPDATEUISTATE => Act::UpdateUiState,
        WM_UAHINITMENU => Act::InitMenu,
        WM_UAHMEASUREMENUITEM => Act::MeasureMenuItem,
        WM_UAHDRAWMENUITEM => Act::MenuItemDrawn,
        WM_GETTEXT => Act::GetText,
        WM_GETTEXTLENGTH => Act::TextLength,
        WM_GETICON => Act::GetIcon,
        WM_SETICON => Act::SetIcon,
        // 子はまず親に問う。親の答えが既定の処理の答え (Windows 実機 guest/dxclick.golden: ダイアログにボタンの WM_MOUSEACTIVATE が届く)。
        WM_MOUSEACTIVATE => match facts.parent() {
            Some(parent) => Act::AskParent(parent),
            None if lparam & ACTIVATION == HTCLIENT => Act::ActivateOnClick,
            None => return Err(User32Case::MouseActivateOffClient),
        },
        // 子は WM_CONTEXTMENU を親へそのまま渡す (Windows 実機 guest/listclick.golden の right)。
        WM_CONTEXTMENU => match facts.parent() {
            Some(parent) => Act::AskParent(parent),
            None => Act::Nothing,
        },
        WM_SETCURSOR => Act::SetCursor,
        WM_RBUTTONUP => Act::ContextMenu,
        WM_CANCELMODE if facts.capture() == Capture::Held => return Err(User32Case::CancelModeWithCapture),
        // 頼まれた所を描くのは持ち主で、既定の処理は何もしない (日本語版 Windows 808 の guest/wizpaint.ja-golden: WM_PRINTCLIENT に PRF_CLIENT)。
        WM_PRINTCLIENT if lparam == PRF_CLIENT => Act::Nothing,
        message if message >= WM_USER || ignored(message) => Act::Nothing,
        _ => return Err(User32Case::OtherLowMessage),
    };
    Ok(act)
}

/// WM_WINDOWPOSCHANGING の WINDOWPOS の旗と、ウィンドウの様式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Changing {
    /// 旗。
    pub flags: u32,
    /// 様式。
    pub style: u32,
}

/// WS_POPUP・WS_CHILD。
const WS_POPUP_OR_CHILD: u32 = 0xC000_0000;

/// WM_WINDOWPOSCHANGING の既定の処理が WM_GETMINMAXINFO を送るか。
///
/// SWP_NOSIZE があれば送らず、無ければ重なるウィンドウ
/// (WS_POPUP も WS_CHILD も無い) には送り (guest/movewin.golden)、ポップアップ (WS_POPUP があり WS_CHILD が無い) と
/// 子 (WS_CHILD があり WS_POPUP が無い) には送らない (guest/swpmove.golden・qlieconf.golden)。
///
/// # 契約
/// - 後: 上の答え @test(sake::guests movewin::the_default_host_matches_windows) @test(sake::guests swpmove::the_default_host_matches_windows) @kani(user_changing_sizes)
#[must_use]
pub const fn changing_sizes(Changing { flags, style }: Changing) -> bool {
    flags & crate::setpos::SWP_NOSIZE == 0 && style & WS_POPUP_OR_CHILD == 0
}
