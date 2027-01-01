//! WM_INITDIALOG の後でダイアログを見せる手順。
//!
//! Windows 実機 (guest/dxmenu.golden は他のアプリが前面で WM_INITDIALOG の中の SetWindowPos がダイアログを活性にしたもの、
//! guest/dlgstart.golden は前面のダイアログの孫のウィンドウがフォーカスを持つもの) の順: WM_INITDIALOG が 0 でない値を返していれば
//! 最初の WS_TABSTOP の子へフォーカスを移し、
//! DM_GETDEFID、WM_CHANGEUISTATE (UIS_INITIALIZE、0)、WM_SHOWWINDOW、WM_WINDOWPOSCHANGING (SWP_SHOWWINDOW)、WM_NCPAINT、
//! WM_ERASEBKGND (既定の処理が WM_CTLCOLORDLG をダイアログ自身へ送って塗る)、WM_WINDOWPOSCHANGED、ダイアログと子の WM_PAINT。
//! その後はメッセージの輪に入る。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_save::Save;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;

use crate::cases::User32Case;
use crate::dialog::end::{Act, Session};
use crate::dialog::keyboard::DM_GETDEFID;
use crate::dialog::state::Modal;
use crate::dialog::proc::{first_tab_stop, initial_focus};
use crate::focus::Focused;
use crate::fronting::{self, Desk, To};
use crate::inquiry::owner;
use crate::restack::Unmeasured;
use crate::window::Family;
use crate::windows::Windows;

/// WM_ACTIVATE。
const WM_ACTIVATE: u32 = 0x0006;
/// WM_PAINT。
const WM_PAINT: u32 = 0x000F;
/// WM_SHOWWINDOW。
const WM_SHOWWINDOW: u32 = 0x0018;
/// WM_NCPAINT。
const WM_NCPAINT: u32 = 0x0085;
/// WM_NCACTIVATE。
const WM_NCACTIVATE: u32 = 0x0086;
/// WM_CHANGEUISTATE。
const WM_CHANGEUISTATE: u32 = 0x0127;
/// UIS_INITIALIZE。
const UIS_INITIALIZE: u32 = 3;
/// WM_DWMNCRENDERINGCHANGED。
const WM_DWMNCRENDERINGCHANGED: u32 = 0x031F;
/// WM_WINDOWPOSCHANGING の旗 (SWP_NOSIZE・SWP_NOMOVE・SWP_NOZORDER・SWP_NOACTIVATE・SWP_SHOWWINDOW)。
const SWP_SHOWING: u32 = 0x0057;

/// 見せるダイアログの WM_WINDOWPOSCHANGED の旗 (SWP_SHOWING と SWP_NOCLIENTSIZE・SWP_NOCLIENTMOVE・記録の無い 0x10000000)。
/// 前面のダイアログには、記録の無い 0x40000000 も付く。
///
/// # 契約
/// - 後: 他のアプリが前面 (`behind`) なら 0x10001857 (guest/dxmenu.golden)、前面なら 0x50001857 (guest/dlgstart.golden) @kani(user_dialog_shown_flags)
#[flux_rs::sig(fn(bool[@behind]) -> u32[if behind { 0x10001857 } else { 0x50001857 }])]
#[must_use]
pub const fn shown_flags(behind: bool) -> u32 {
    if behind { 0x1000_1857 } else { 0x5000_1857 }
}

/// 値の引数を 0 にしないメッセージを送る段。
const fn send(hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Act {
    Act::Send { hwnd, message, wparam, lparam }
}

/// ダイアログを見せる手順の読むもの。
pub trait Stage: Session + Focused {
    /// ゲストの登録したクラスのウィンドウか。
    fn guest(&self, hwnd: Hwnd) -> bool;
    /// 既定の IME のウィンドウがすぐ上にいるウィンドウ。
    fn ime_host(&self) -> Option<Hwnd>;
    /// ゲストの登録したクラス (システムのクラスを受け継いだものも) のウィンドウか。
    fn guest_class(&self, hwnd: Hwnd) -> bool;
}

/// 出した箱の最初の描画の段: 非クライアント、背景、(動いた知らせ `moved`)、箱と子の WM_PAINT、ホストへ見せる。
///
/// # 契約
/// - 後: 上の順の段 @test(dialog::show::tests::the_first_paint_goes_from_the_frame_to_the_children) @test(sake::guests dlgowner::the_default_host_matches_windows)
#[must_use]
pub fn painted(hwnd: Hwnd, children: &[Hwnd], moved: Option<Act>) -> Vec<Act> {
    let mut acts = vec![send(hwnd, WM_NCPAINT, 1, 0), Act::Erase(hwnd)];
    acts.extend(moved);
    acts.push(send(hwnd, WM_PAINT, 0, 0));
    acts.extend(children.iter().map(|child| send(*child, WM_PAINT, 0, 0)));
    acts.push(Act::Present(hwnd));
    acts
}

/// 見せる段 (WM_SHOWWINDOW からダイアログと子の WM_PAINT まで)。
///
/// # 契約
/// - 後: 見せて描く段の並び @test(dialog::show::tests::showing_exposes_the_visible_children) @test(sake::guests dxmenu::the_default_host_matches_windows)
#[must_use]
pub fn showing(windows: &Windows, behind: bool, hwnd: Hwnd) -> Vec<Act> {
    let children = windows.visible_descendants(hwnd);
    let mut acts = vec![send(hwnd, WM_SHOWWINDOW, 1, 0), Act::Changing { hwnd, after: 0, flags: SWP_SHOWING }, Act::ShowFamily(hwnd)];
    acts.extend(children.iter().map(|child| Act::Expose(*child)));
    let moved = Act::Changed { hwnd, flags: shown_flags(behind) };
    acts.extend(painted(hwnd, &children, Some(moved)));
    acts
}

/// 見せる前にダイアログ `hwnd` へ DM_GETDEFID を送る段。既定の番号を決めていないモーダルのダイアログには送らない
/// (Windows 実機 guest/dlgnodef.golden)。
fn asking(modal: Option<&Modal>, hwnd: Hwnd) -> Option<Act> {
    modal.is_some_and(|modal| modal.def_chosen).then(|| send(hwnd, DM_GETDEFID, 0, 0))
}

/// 隠れたモードレスのダイアログを活性にしてフォーカスを移した後の最後のエラー。日本語の Windows (808 の測定) は ERROR_FILE_NOT_FOUND、
/// 英語の Windows (CI) は ERROR_INVALID_HANDLE。
const fn activation_error(code_page: CodePage) -> WinError {
    match code_page {
        CodePage::Japanese => WinError::FILE_NOT_FOUND,
        CodePage::Western => WinError::INVALID_HANDLE,
    }
}

/// モードレスのダイアログがどこから活性を受けたか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Woken {
    /// 他のアプリが前面の、アプリに活性のウィンドウの無いところから (WM_ACTIVATEAPP を受ける)。
    FromOtherApp,
    /// 持ち主の子になった同じ組の活性のダイアログから。
    WithinGroup,
}

/// 活性にしたモードレスのダイアログ `hwnd` の初めのフォーカスの行き先 ([`initial_focus`]) へフォーカスを移し、DM_GETDEFID と WM_CHANGEUISTATE を送る段。
///
/// 他のアプリから活性を受けた見えないテンプレートの最後のエラーは言語の版で決まる。見えるテンプレート (`visible`) は見せた後で
/// 0 (Windows 実機 guest/dlgshown.golden)、同じ組の中で活性を受けたものも 0 (guest/dlgmade.golden)。
///
/// # Errors
///
/// 行き先の無いダイアログ。
///
/// # 契約
/// - 後: 上の段の列 @test(dialog::show::tests::a_hidden_modeless_box_keeps_the_activation_error) @test(sake::guests dlgmodeless::the_default_host_matches_windows)
pub fn focused(stage: &dyn Stage, hwnd: Hwnd, visible: bool, woken: Woken, code_page: CodePage) -> Result<Vec<Act>, User32Case> {
    let first = initial_focus(stage.windows(), hwnd).ok_or(User32Case::DialogWithoutTabStop)?;
    let mut acts = vec![Act::Focus(first)];
    // フォーカスの行き先がシステムの押しボタンでなければ、既定の番号が無くても DM_GETDEFID を送る (Windows 実機
    // guest/toolframe.golden と、押しボタンへ移して送らない guest/dlgnodef.golden)。
    let restores = stage.push_default(first).is_none();
    acts.extend(if restores { Some(send(hwnd, DM_GETDEFID, 0, 0)) } else { asking(stage.modal(hwnd), hwnd) });
    acts.push(send(hwnd, WM_CHANGEUISTATE, UIS_INITIALIZE, 0));
    if visible {
        acts.extend(showing(stage.windows(), stage.behind(), hwnd));
        acts.push(Act::Succeed);
    } else {
        acts.push(match woken {
            Woken::FromOtherApp => Act::Error(activation_error(code_page)),
            Woken::WithinGroup => Act::Succeed,
        });
    }
    Ok(acts)
}

/// 活性にしないモードレスのダイアログの WM_INITDIALOG の後の段。
///
/// # 契約
/// - 後: WM_CHANGEUISTATE (UIS_INITIALIZE、0) を送る段 @test(sake::guests dlgmodeless::the_default_host_matches_windows)
#[must_use]
pub fn quiet(hwnd: Hwnd) -> Vec<Act> {
    vec![send(hwnd, WM_CHANGEUISTATE, UIS_INITIALIZE, 0)]
}

/// ダイアログを見せる始め方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    /// 活性のウィンドウがまだ無いので、隠れたまま活性にしてから始め直す。
    Activate {
        /// 持ち主。
        owner: Option<Hwnd>,
        /// 活性にする前の後ろ (持ち主が無ければ既定の IME のウィンドウ)。
        behind: Activating,
    },
    /// 前面の持ち主から活性を移してから始め直す段。
    TakeOver(Vec<Act>),
    /// 見せて輪に入る。
    Show {
        /// 見せる前の段。
        before: Vec<Act>,
        /// 持ち主が見えるので、WM_DWMNCRENDERINGCHANGED を見せる前に受け取る。
        early: bool,
        /// WM_DWMNCRENDERINGCHANGED の後の段。
        after: Vec<Act>,
    },
}

/// 活性にする前の後ろ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activating {
    /// 既定の IME のウィンドウ。
    ImeWindow,
    /// 他のアプリ。
    OtherApp,
}

/// スレッド `thread` のダイアログ `hwnd` の見せ方を決める。
///
/// # Errors
///
/// 別のスレッドの持ち主、活性にできる形でない、フォーカスが最初の WS_TABSTOP の子にもゲストの子孫にも無い、測っていない重なり。
///
/// # 契約
/// - 後: 上の始め方 @test(dialog::show::tests::an_inactive_thread_activates_first) @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests dlgstart::the_default_host_matches_windows)
pub fn start(stage: &dyn Stage, thread: ThreadId, hwnd: Hwnd) -> Result<Start, User32Case> {
    let windows = stage.windows();
    let holder = match windows.get(&hwnd).map(|window| window.family) {
        Some(Family::Owned { owner }) => Some(owner),
        Some(Family::Top | Family::Child { .. }) | None => None,
    };
    // 別のスレッドの持ち主のダイアログは、見せずに閉じる形だけを扱う。
    if holder.and_then(|owner| windows.get(&owner)).is_some_and(|owner| owner.thread != thread) {
        return Err(User32Case::DialogOwner);
    }
    let first = first_tab_stop(windows, hwnd);
    let shown_owner = |owner: Hwnd| windows.get(&owner).is_some_and(crate::window::Window::visible);
    // 活性のウィンドウがまだ無く、持ち主が無いか隠れていれば、隠れたまま活性にしてから見せる列へ戻る (Windows 実機
    // guest/dlgsplash.golden・dlgplain.golden)。
    if stage.active().is_none() && holder.is_none_or(|owner| !shown_owner(owner)) {
        let behind = if holder.is_none() { Activating::ImeWindow } else { Activating::OtherApp };
        return Ok(Start::Activate { owner: holder, behind });
    }
    if stage.active() != Some(hwnd) {
        // 活性を持つのは持ち主か、持ち主の持つ別のウィンドウ。
        let held = stage.active().filter(|_| !stage.behind()).filter(|held| {
            holder.is_some_and(|holder| holder == *held || windows.get(held).is_some_and(|window| owner(window.family) == Some(holder)))
        });
        let (Some(held), Some(first)) = (held, first) else { return Err(User32Case::DialogShowInactive) };
        return taken_over(stage, hwnd, (held, first)).map(Start::TakeOver);
    }
    let focus = stage.focus(thread);
    let modal = stage.modal(hwnd);
    // WM_INITDIALOG が 0 を返して自分でフォーカスを置いたダイアログは、フォーカスを動かさず DM_GETDEFID も送らない
    // (プロパティシート、guest/sheetshow.golden)。
    let placed = focus != first
        && modal.is_some_and(|modal| modal.focus.is_none())
        && focus.is_some_and(|focus| windows.descendants(hwnd).contains(&focus));
    let mut before = Vec::new();
    if focus != first && !placed {
        // WM_INITDIALOG が 0 でない値を返したら、子孫のゲストのウィンドウにあるフォーカスを最初の WS_TABSTOP の子へ移す。
        let (Some(focus), Some(first)) = (focus, first) else { return Err(User32Case::DialogFocusElsewhere) };
        let asked = modal.is_some_and(|modal| modal.focus == Some(first));
        if !asked || !stage.guest(focus) || !windows.descendants(hwnd).contains(&focus) {
            return Err(User32Case::DialogFocusElsewhere);
        }
        before.push(Act::Focus(first));
    }
    before.extend(asking(modal, hwnd).filter(|_| !placed));
    before.push(send(hwnd, WM_CHANGEUISTATE, UIS_INITIALIZE, 0));
    // 見える持ち主のあるダイアログは、WM_DWMNCRENDERINGCHANGED (1) を見せる前に受ける (guest/dlgfront.golden)。
    let early = holder.is_some_and(shown_owner);
    // 持ち主もダイアログなら、その子のボタンの描き残しを箱を見せる前に描く (guest/dlgdeep.golden)。
    let mut after: Vec<Act> = holder.filter(|owner| early && stage.modal(*owner).is_some()).into_iter().flat_map(|owner| windows.visible_descendants(owner)).map(Act::Flush).collect();
    after.extend(showing(windows, stage.behind(), hwnd));
    Ok(Start::Show { before, early, after })
}

/// 見せる前に受け取る WM_DWMNCRENDERINGCHANGED の段。
///
/// # 契約
/// - 後: wParam 1 の WM_DWMNCRENDERINGCHANGED を送る段 @test(sake::guests dlgfront::the_default_host_matches_windows)
#[must_use]
pub const fn rendering(hwnd: Hwnd) -> Act {
    send(hwnd, WM_DWMNCRENDERINGCHANGED, 1, 0)
}

/// 前面の持ち主 `owner` から、まだ見せていないダイアログ `hwnd` へ活性を移してフォーカスを最初の WS_TABSTOP の子 `first` へ当てる段
/// (Windows 実機 guest/dlgfront.golden: 持ち主の WM_NCACTIVATE (0)・WM_ACTIVATE (0)、二つの WM_WINDOWPOSCHANGING、ダイアログの
/// WM_NCACTIVATE (1)・WM_ACTIVATE (1))。
fn taken_over(stage: &dyn Stage, hwnd: Hwnd, (holder, first): (Hwnd, Hwnd)) -> Result<Vec<Act>, User32Case> {
    let windows = stage.windows();
    let owned = |window: Hwnd| windows.get(&window).and_then(|window| owner(window.family));
    let desk = Desk { order: stage.front_first(), ime_host: stage.ime_host() };
    let plan = fronting::plan(desk, hwnd, To::Active, owned).map_err(|_unmeasured: Unmeasured| User32Case::OtherZOrder)?;
    let mut acts = vec![Act::Succeed, Act::Yield { from: holder, to: hwnd }, send(holder, WM_ACTIVATE, 0, hwnd.0)];
    acts.extend(plan.changing.iter().map(|told| Act::Changing { hwnd: told.window, after: told.behind.word(), flags: told.flags }));
    acts.extend([Act::Raise(hwnd), Act::Activate(hwnd), send(hwnd, WM_NCACTIVATE, 1, holder.0), send(hwnd, WM_ACTIVATE, 1, holder.0), Act::Focus(first)]);
    Ok(acts)
}
