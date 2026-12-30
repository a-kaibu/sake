//! WM_INITDIALOG の後でダイアログを見せる。
//!
//! Windows 実機 (guest/dxmenu.golden は他のアプリが前面で WM_INITDIALOG の中の SetWindowPos がダイアログを活性にしたもの、
//! guest/dlgstart.golden は前面のダイアログの孫のウィンドウがフォーカスを持つもの) の順: WM_INITDIALOG が 0 でない値を返していれば
//! 最初の WS_TABSTOP の子へフォーカスを移し、
//! DM_GETDEFID、WM_CHANGEUISTATE (UIS_INITIALIZE、0)、WM_SHOWWINDOW、WM_WINDOWPOSCHANGING (SWP_SHOWWINDOW)、WM_NCPAINT、
//! WM_ERASEBKGND (既定の処理が WM_CTLCOLORDLG をダイアログ自身へ送って塗る)、WM_WINDOWPOSCHANGED、ダイアログと子の WM_PAINT。
//! その後はメッセージの輪 ([`super::modal`]) に入る。

use crate::seq::Words;
use kome::ThreadId;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::error::WinError;
use sake::run::CodePage;
use super::modal;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use crate::defproc::WM_ERASEBKGND;
use crate::input::api::{WM_NCPAINT, WM_SHOWWINDOW};
use crate::input::{WM_ACTIVATE, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use crate::retrieve::WM_PAINT;
use crate::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::{Family, Hwnd, Role, family};
use crate::defproc::WM_DWMNCRENDERINGCHANGED;
use crate::group::yield_steps;
use crate::input::front;
use crate::input::focus::Behind;
use sake_user32_core::fronting::{self, Desk, Plan, To};
use sake_user32_core::restack::Unmeasured;

use super::DM_GETDEFID;
use crate::derived::{UIS_INITIALIZE, WM_CHANGEUISTATE};

/// WM_WINDOWPOSCHANGING の旗 (SWP_NOSIZE・SWP_NOMOVE・SWP_NOZORDER・SWP_NOACTIVATE・SWP_SHOWWINDOW)。
const SWP_SHOWING: u32 = 0x0057;
/// 見せるダイアログの WM_WINDOWPOSCHANGED の旗 ([`SWP_SHOWING`] と SWP_NOCLIENTSIZE・SWP_NOCLIENTMOVE・記録の無い 0x10000000)。
/// 前面のダイアログには、記録の無い 0x40000000 も付く。
///
/// # 契約
/// - 後: 他のアプリが前面 (`behind`) なら 0x10001857 (guest/dxmenu.golden)、前面なら 0x50001857 (guest/dlgstart.golden) @kani(user_dialog_shown_flags)
#[flux_rs::sig(fn(bool[@behind]) -> u32[if behind { 0x10001857 } else { 0x50001857 }])]
pub(super) const fn shown_flags(behind: bool) -> u32 {
    if behind { 0x1000_1857 } else { 0x5000_1857 }
}

/// モードレスのダイアログ `hwnd` の WM_INITDIALOG の後: `asked` (答えが 0 でなく EndDialog していない) なら活性にしてから最初の WS_TABSTOP の子へ
/// フォーカスを移し、テンプレートに WS_VISIBLE (`visible`) があれば見せ ([`focused`])、そうでなければ WM_CHANGEUISTATE (UIS_INITIALIZE、0) を
/// 送って `hwnd` を返す。
///
/// # 契約
/// - 拒む: [`crate::input::focus::activate_hidden`] の拒むもの、フォーカスを移さない見えるテンプレート (測っていない)
/// - 後: 上の段の列を始め、終われば `hwnd` を返す @test(sake::guests dlgmodeless::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
pub(super) fn modeless(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, asked: bool, visible: bool) -> Result<Reply, End> {
    if asked {
        let owner = match ctx.dll().window(hwnd.0).map(|window| window.family) {
            Some(Family::Owned { owner }) => Some(owner),
            Some(Family::Top | Family::Child { .. }) | None => None,
        };
        return crate::input::focus::activate_hidden(ctx, hwnd, (owner, Behind::OtherApp), Done::DialogFocus { hwnd, visible });
    }
    if visible {
        return Err(unsupported("CreateDialogParamA", User32Case::ModelessVisible));
    }
    let steps = vec![Step::Send(Send::values(hwnd, Words { message: WM_CHANGEUISTATE, wparam: UIS_INITIALIZE, lparam: 0 }))];
    seq::run(ctx, thread, steps, Done::Value(hwnd.0))
}

/// 隠れたモードレスのダイアログを活性にしてフォーカスを移した後の最後のエラー。
///
/// # 契約
/// - 後: 日本語の Windows (808 の測定) は ERROR_FILE_NOT_FOUND、英語の Windows (CI) は ERROR_INVALID_HANDLE @test(sake::guests dlgmodeless::the_default_host_matches_windows)
const fn activation_error(code_page: CodePage) -> WinError {
    match code_page {
        CodePage::Japanese => WinError::FILE_NOT_FOUND,
        CodePage::Western => WinError::INVALID_HANDLE,
    }
}

/// 活性にしたモードレスのダイアログ `hwnd` の最初の WS_TABSTOP の子へフォーカスを移し、DM_GETDEFID と WM_CHANGEUISTATE を送って
/// `hwnd` を返す。見えないテンプレートの最後のエラーは [`activation_error`]、見えるテンプレート (`visible`) は見せた後で 0
/// (Windows 実機 guest/dlgshown.golden)。
///
/// # 契約
/// - 拒む: WS_TABSTOP の子の無いダイアログなら `End`
/// - 後: 上の段の列を始め、終われば `hwnd` を返す @test(sake::guests dlgmodeless::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
pub(crate) fn focused(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, visible: bool) -> Result<Reply, End> {
    const API: &str = "CreateDialogParamA";
    let first = super::first_tab_stop(&ctx.dll().windows, hwnd).ok_or(unsupported(API, User32Case::DialogWithoutTabStop))?;
    let mut steps = vec![Step::Focus(first)];
    steps.extend(asking(ctx.dll(), hwnd));
    steps.push(Step::Send(Send::values(hwnd, Words { message: WM_CHANGEUISTATE, wparam: UIS_INITIALIZE, lparam: 0 })));
    if visible {
        steps.extend(showing(ctx.dll(), hwnd));
        steps.push(Step::Succeed);
    } else {
        steps.push(Step::Error(activation_error(ctx.core().code_page)));
    }
    seq::run(ctx, thread, steps, Done::Value(hwnd.0))
}

/// 見せる前にダイアログ `hwnd` へ DM_GETDEFID を送る段。既定の番号を決めていないダイアログには送らない
/// (Windows 実機 guest/dlgnodef.golden)。
///
/// # 契約
/// - 後: 番号を決めたダイアログなら DM_GETDEFID を送る段、他は無し @test(sake::guests dlgnodef::the_default_host_matches_windows)
fn asking(user: &User, hwnd: Hwnd) -> Option<Step> {
    super::modal(user, hwnd).is_some_and(|modal| modal.def_chosen).then(|| Step::Send(Send::values(hwnd, Words { message: DM_GETDEFID, wparam: 0, lparam: 0 })))
}

/// ダイアログ `hwnd` を見せて、メッセージの輪に入る。
///
/// # 契約
/// - 拒む: ダイアログが活性にできる形でないか、フォーカスが最初の WS_TABSTOP の子にもゲストの子孫にも無ければ `End` (測っていない)
/// - 後: モジュールの説明の列を始め、終われば [`super::modal::begin`] @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
pub(crate) fn start(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Reply, End> {
    const API: &str = "DialogBoxParamA";
    let user = ctx.dll();
    let owner = match user.window(hwnd.0).map(|window| window.family) {
        Some(Family::Owned { owner }) => Some(owner),
        Some(Family::Top | Family::Child { .. }) | None => None,
    };
    // 別のスレッドの持ち主のダイアログは、見せずに閉じる形だけを扱う。
    if owner.and_then(|owner| user.window(owner.0)).is_some_and(|owner| owner.thread != thread) {
        return Err(unsupported(API, User32Case::DialogOwner));
    }
    let first = super::first_tab_stop(&user.windows, hwnd);
    // 活性のウィンドウがまだ無く、持ち主が無いか隠れていれば、隠れたまま活性にしてから見せる列へ戻る (Windows 実機
    // guest/dlgsplash.golden・dlgplain.golden)。
    if user.desktop.activation.active().is_none() && owner.is_none_or(|owner| !user.window(owner.0).is_some_and(crate::Window::visible)) {
        let behind = if owner.is_none() { Behind::ImeWindow } else { Behind::OtherApp };
        return crate::input::focus::activate_hidden(ctx, hwnd, (owner, behind), Done::DialogShow(hwnd));
    }
    if user.desktop.activation.active() != Some(hwnd) {
        // 活性を持つのは持ち主か、持ち主の持つ別のウィンドウ。
        let held = user.desktop.activation.active().filter(|_| !user.desktop.activation.behind()).filter(|held| {
            owner.is_some_and(|owner| owner == *held || user.window(held.0).is_some_and(|window| family::owner(window.family) == Some(owner)))
        });
        let (Some(held), Some(first)) = (held, first) else { return Err(unsupported(API, User32Case::DialogShowInactive)) };
        return taken_over(ctx, thread, hwnd, (held, first));
    }
    let focus = user.queues.get(&thread).and_then(|queue| queue.focus.hwnd());
    // WM_INITDIALOG が 0 を返して自分でフォーカスを置いたダイアログは、フォーカスを動かさず DM_GETDEFID も送らない
    // (プロパティシート、guest/sheetshow.golden)。
    let placed = focus != first
        && super::modal(user, hwnd).is_some_and(|modal| modal.focus.is_none())
        && focus.is_some_and(|focus| user.windows.descendants(hwnd).contains(&focus));
    let refocus = if focus == first || placed {
        None
    } else {
        // WM_INITDIALOG が 0 でない値を返したら、子孫のゲストのウィンドウにあるフォーカスを最初の WS_TABSTOP の子へ移す。
        let (Some(focus), Some(first)) = (focus, first) else { return Err(unsupported(API, User32Case::DialogFocusElsewhere)) };
        let asked = super::modal(user, hwnd).is_some_and(|modal| modal.focus == Some(first));
        let guest = user.window(focus.0).is_some() && *user.roles.of(focus) == Role::Guest;
        if !asked || !guest || !user.windows.descendants(hwnd).contains(&focus) {
            return Err(unsupported(API, User32Case::DialogFocusElsewhere));
        }
        Some(Step::Focus(first))
    };
    let mut steps: Vec<Step> = refocus.into_iter().collect();
    steps.extend(asking(user, hwnd).filter(|_| !placed));
    steps.push(Step::Send(Send::values(hwnd, Words { message: WM_CHANGEUISTATE, wparam: UIS_INITIALIZE, lparam: 0 })));
    let shows = showing(user, hwnd);
    // 見える持ち主のあるダイアログは、WM_DWMNCRENDERINGCHANGED (1) を見せる前に受ける (guest/dlgfront.golden)。
    let early = owner.is_some_and(|owner| user.window(owner.0).is_some_and(crate::Window::visible));
    if early && modal::take_rendering(ctx, thread, hwnd) {
        steps.push(Step::Send(Send::values(hwnd, Words { message: WM_DWMNCRENDERINGCHANGED, wparam: 1, lparam: 0 })));
    }
    steps.extend(shows);
    seq::run(ctx, thread, steps, Done::Modal(hwnd))
}

/// 前面の持ち主 `owner` から、まだ見せていないダイアログ `hwnd` へ活性を移してフォーカスを最初の WS_TABSTOP の子 `first` へ当て、
/// もう一度 [`start`] へ進む (Windows 実機 guest/dlgfront.golden: 持ち主の WM_NCACTIVATE (0)・WM_ACTIVATE (0)、二つの
/// WM_WINDOWPOSCHANGING、ダイアログの WM_NCACTIVATE (1)・WM_ACTIVATE (1))。
///
/// # 契約
/// - 拒む: [`fronting::plan`] の扱わない重なりなら `End`
/// - 後: 上の列を始め、終われば [`start`] @test(sake::guests dlgfront::the_default_host_matches_windows)
fn taken_over(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, (owner, first): (Hwnd, Hwnd)) -> Result<Reply, End> {
    const API: &str = "DialogBoxParamA";
    let user = ctx.dll();
    let owned = |window: Hwnd| user.windows.get(&window).and_then(|window| family::owner(window.family));
    let desk = Desk { order: user.desktop.stack.front_first(), ime_host: user.desktop.ime_host };
    let plan: Plan<Hwnd> = fronting::plan(desk, hwnd, To::Active, owned).map_err(|_unmeasured: Unmeasured| unsupported(API, User32Case::OtherZOrder))?;
    let mut steps = vec![Step::Succeed];
    steps.extend(yield_steps(owner, hwnd));
    steps.extend(plan.changing.iter().map(|one| front::placing(WM_WINDOWPOSCHANGING, one)));
    steps.push(Step::Effect(Effect::Raise(hwnd)));
    steps.push(Step::Effect(Effect::Activate(hwnd)));
    steps.push(Step::Send(Send::values(hwnd, Words { message: WM_NCACTIVATE, wparam: 1, lparam: owner.0 })));
    steps.push(Step::Send(Send::values(hwnd, Words { message: WM_ACTIVATE, wparam: 1, lparam: owner.0 })));
    steps.push(Step::Focus(first));
    seq::run(ctx, thread, steps, Done::DialogShow(hwnd))
}

/// 見せる段 (WM_SHOWWINDOW からダイアログと子の WM_PAINT まで)。
///
/// # 契約
/// - 後: 見せて描く段の並び @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests dlgshown::the_default_host_matches_windows)
fn showing(user: &User, hwnd: Hwnd) -> Vec<Step> {
    let children = user.windows.visible_descendants(hwnd);
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd, message, wparam, lparam, check });
    let mut steps = vec![
        Step::Send(Send::values(hwnd, Words { message: WM_SHOWWINDOW, wparam: 1, lparam: 0 })),
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd, after: 0, rect: [0; 4], flags: SWP_SHOWING }), Check::Nothing),
        Step::Effect(Effect::ShowFamily(hwnd)),
    ];
    steps.extend(children.iter().map(|child| Step::Effect(Effect::Expose(*child))));
    let moved = send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd, after: 0, flags: shown_flags(user.desktop.activation.behind()) }, Check::Nothing);
    steps.extend(painted(hwnd, &children, Some(moved)));
    steps
}

/// 出した箱の最初の描画の段: 非クライアント、背景、(動いた知らせ `moved`)、箱と子の WM_PAINT、ホストへ見せる。
///
/// # 契約
/// - 後: 上の順の段 @test(sake::guests dlgowner::the_default_host_matches_windows) @test(sake::guests msgbox::the_default_host_matches_windows)
pub(crate) fn painted(hwnd: Hwnd, children: &[Hwnd], moved: Option<Step>) -> Vec<Step> {
    let send = |message, wparam, check| Step::Send(Send { hwnd, message, wparam, lparam: Param::Value(0), check });
    let mut steps = vec![send(WM_NCPAINT, Param::Value(1), Check::Nothing), send(WM_ERASEBKGND, Param::Dc, Check::Erase(hwnd))];
    steps.extend(moved);
    steps.push(Step::Send(Send::values(hwnd, Words { message: WM_PAINT, wparam: 0, lparam: 0 })));
    steps.extend(children.iter().map(|child| Step::Send(Send::values(*child, Words { message: WM_PAINT, wparam: 0, lparam: 0 }))));
    steps.push(Step::Effect(Effect::Present(hwnd)));
    steps
}
