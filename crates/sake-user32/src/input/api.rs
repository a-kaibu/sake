//! 表示・活性化・フォーカス・カーソル・キーの状態・入力の関数。
//!
//! Windows 実機 (guest/input.golden) の順: 隠れたポップアップを見せると WM_SHOWWINDOW、
//! WM_WINDOWPOSCHANGING (SWP_SHOWWINDOW)、Z 順の WM_WINDOWPOSCHANGING、活性化 (WM_ACTIVATEAPP・
//! WM_NCACTIVATE・WM_ACTIVATE・フォーカス)、WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED を送り、
//! 0 を返す。見えるウィンドウへの SW_SHOW は何も送らず 0x18 を返す。

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent};
use sake::win::args::{ShowCommand, VirtualKey};
use crate::{cases::User32Case, input::cases::InputCase};
use sake::win::ctx::Ctx;
use sake::win::portable::MsgAt;
use crate::User;
use crate::input::{self, Focused, Place, OTHER_APP_THREAD, WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, deactivation_steps, deliver, size_and_move};
use crate::input::show::show_active;
use sake_user32_core::keys::{VK_MENU, VK_PACKET, us_char};
use crate::msg::{post, read_msg};
use crate::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::{Hwnd, Message};
use sake::end::End;
use sake::host::Vk;
use sake::win::api::{FALSE, TRUE, unsupported};
use sake::win::{Reply, state};

/// SW_HIDE・SW_SHOWNORMAL・SW_SHOW・SW_SHOWDEFAULT。
pub(crate) const SW_HIDE: u32 = 0;
/// SW_FORCEMINIMIZE。
const SW_FORCEMINIMIZE: u32 = 11;
const SW_SHOWNORMAL: u32 = 1;
const SW_SHOW: u32 = 5;
const SW_SHOWNOACTIVATE: u32 = 4;
const SW_SHOWNA: u32 = 8;
const SW_SHOWDEFAULT: u32 = 10;
const SW_RESTORE: u32 = 9;
/// 見えるウィンドウへの ShowWindow の結果 (Windows 実機)。
pub(crate) const WAS_VISIBLE: u32 = 0x18;
/// WM_SHOWWINDOW・WM_NCPAINT・WM_ERASEBKGND。
pub(crate) const WM_SHOWWINDOW: u32 = 0x0018;
pub(crate) const WM_NCPAINT: u32 = 0x0085;
pub(crate) const WM_ERASEBKGND: u32 = 0x0014;
/// 見せるときの SWP の組 (SWP_SHOWWINDOW・SWP_NOSIZE・SWP_NOMOVE)。
pub(crate) const SWP_SHOW: u32 = 0x0043;
/// 見せ終えたときの WM_WINDOWPOSCHANGED の組 (Windows 実機)。
pub(crate) const SWP_SHOWN: u32 = 0x1000_1843;
/// WM_KEYDOWN・WM_KEYUP・WM_CHAR・WM_SYSKEYDOWN・WM_SYSKEYUP。
const WM_KEYDOWN: u32 = 0x0100;
const WM_KEYUP: u32 = 0x0101;
pub(crate) const WM_CHAR: u32 = 0x0102;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_SYSKEYUP: u32 = 0x0105;

/// 呼んだスレッドの、見えるか隠れたウィンドウ。
///
/// # 契約
/// - 拒む: 無いウィンドウか、別のスレッドのウィンドウなら `End`
/// - 後: 呼んだスレッドの、見えるか隠れたそのウィンドウ
#[flux_rs::spec(fn(&Ctx<User>, &str, u32) -> Result<&crate::Window, End>)]
pub(crate) fn own_window<'w>(ctx: &'w Ctx<'_, '_, User>, api: &'static str, hwnd: u32) -> Result<&'w crate::Window, End> {
    let at = ctx.at();
    let window = ctx.dll().window(hwnd).ok_or_else(|| unsupported(api, User32Case::MissingWindow))?;
    if window.thread != at.thread {
        return Err(unsupported(api, User32Case::OtherThreadsWindow));
    }
    Ok(window)
}

/// 活性のウィンドウが別のスレッドのものなら、それを非活性にする (そのスレッドへ積む)。前に活性
/// だったスレッドの番号 (無ければ他のアプリ)。
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd) -> Result<u32, End>)]
pub(crate) fn take_activation(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd) -> Result<u32, End> {
    let at = ctx.at();
    let own = ctx.core().thread_id(at.thread).ok_or(state("スレッドの状態が無い"))?;
    if ctx.dll().desktop.activation.coming().is_some() {
        return Err(unsupported(api, User32Case::ForegroundComing));
    }
    let Some(active) = ctx.dll().desktop.activation.active() else { return Ok(OTHER_APP_THREAD) };
    let thread = ctx.dll().window(active.0).ok_or(state("活性のウィンドウが無い"))?.thread;
    if thread == at.thread && active == hwnd {
        return Err(unsupported(api, User32Case::ShowActiveHidden));
    }
    if thread == at.thread {
        return Err(unsupported(api, User32Case::ActivateFromSameThreadWindow));
    }
    let previous = ctx.core().thread_id(thread).ok_or(state("スレッドの状態が無い"))?;
    ctx.dll_mut().desktop.activation.deactivate();
    let (user, _, env) = ctx.parts();
    deliver(user, env, active, deactivation_steps(active, own))?;
    Ok(previous)
}

/// `ShowWindowAsync(hwnd, command)`。
///
/// # 契約
/// - 後: 無いウィンドウなら ERROR_INVALID_WINDOW_HANDLE で FALSE。あれば持ち主のスレッドの列に積んで TRUE (最後のエラーは
///   変えない)。見せる・隠すは、持ち主のスレッドが投函の尽きた取り出しで行う @test(sake::guests showasync::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, ShowCommand)) -> Result<Reply, End>)]
pub(crate) fn show_window_async(ctx: &mut Ctx<'_, '_, User>, (hwnd, command): (Hwnd, ShowCommand)) -> Result<Reply, End> {
    let thread = match crate::api::window_or_fail(ctx, hwnd.0, 0)? {
        Ok(window) => window.thread,
        Err(reply) => return Ok(reply),
    };
    let (user, _, env) = ctx.parts();
    crate::msg::ensure_queue(user, env, thread)?;
    let queue = crate::msg::queue(user, thread)?;
    queue.show_asked();
    let wake = queue.wake;
    user.shows.entry(thread).or_default().push(Step::ShowAsync { hwnd, command: command.0 });
    crate::msg::signal_from(env, thread, wake)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 別のスレッドのウィンドウ、[`show_framed`] の拒む枠つきのウィンドウ、見えるウィンドウへの SW_SHOWNORMAL、SW_SHOW・SW_SHOWNORMAL 以外、他のアプリが前面のときなら `End`
/// - 後: 無いウィンドウなら ERROR_INVALID_WINDOW_HANDLE で FALSE @test(sake::guests showmissing::the_default_host_matches_windows)。隠れたウィンドウへの SW_HIDE は何も送らず FALSE。隠れた活性のウィンドウへの SW_SHOW と、枠つきでメニューの行が無ければ SW_SHOWDEFAULT は [`show_active`]。他の隠れた枠つきのウィンドウは [`show_framed`]。見えるウィンドウへの SW_SHOW なら前から見えていたと返す。隠れていれば前の活性を外し、WM_SHOWWINDOW から WM_WINDOWPOSCHANGED までの Windows と同じ順の列を始める
/// - 順序: 前の活性を外してから、見せる・活性にする・描く列を Windows と同じ順で送る。最後のエラーは WM_SHOWWINDOW の後で 0 にする (guest/imewnd.golden)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, ShowCommand)) -> Result<Reply, End>)]
pub(crate) fn show_window(ctx: &mut Ctx<'_, '_, User>, (hwnd, command): (Hwnd, ShowCommand)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "ShowWindow";
    if let Err(reply) = crate::api::own_window_or_fail(ctx, API, hwnd.0)? {
        return Ok(reply);
    }
    if matches!(command.0, SW_HIDE | SW_SHOW) && let Some((was, steps)) = crate::control::hide::change(ctx.dll(), hwnd, command.0 == SW_SHOW).or_else(|| crate::control::hide::change_shown(ctx.dll(), hwnd, command.0 == SW_SHOW)) {
        return seq::run(ctx, at.thread, steps, Done::Value(if was { WAS_VISIBLE } else { FALSE }));
    }
    if command.0 == SW_HIDE && let Some(steps) = crate::control::hide::hide_focused(ctx.dll(), hwnd) {
        return seq::run(ctx, at.thread, steps, Done::Value(WAS_VISIBLE));
    }
    if command.0 == SW_SHOW && let Some(control) = crate::control::own_control(ctx.dll(), hwnd)
        && let Some(steps) = crate::control::hide::show_steps(ctx.dll(), control)
    {
        return seq::run(ctx, at.thread, steps, Done::Value(0));
    }
    let window = own_window(ctx, API, hwnd.0)?;
    // 隠れたウィンドウを隠しても何も送らず、前は隠れていたと返す (SDL 1.2 は作った直後に隠す)。隠れたウィンドウへの
    // SW_FORCEMINIMIZE も何も送らない (guest/showcmds.golden)。
    if !window.visible() && matches!(command.0, SW_HIDE | SW_FORCEMINIMIZE) {
        return Ok(Reply::Return(FALSE));
    }
    if (ctx.dll().roles.of(hwnd).guest_class() || matches!(ctx.dll().roles.of(hwnd), crate::Role::Dialog(_))) && let crate::Family::Child { parent, .. } = window.family {
        return match (window.visible(), command.0) {
            (true, SW_SHOW | SW_SHOWNORMAL | SW_SHOWNOACTIVATE | SW_SHOWNA | SW_RESTORE | SW_SHOWDEFAULT) => Ok(Reply::Return(WAS_VISIBLE)),
            (true, SW_HIDE) => crate::child::hide(ctx, hwnd, parent),
            (false, SW_SHOW | SW_SHOWNORMAL | SW_SHOWNOACTIVATE | SW_SHOWNA | SW_RESTORE | SW_SHOWDEFAULT) => crate::child::show(ctx, hwnd, parent),
            (_, _) => Err(unsupported(API, User32Case::OtherShowForChild)),
        };
    }
    if !crate::family::listed(window.family) {
        return Err(unsupported(API, User32Case::PlacedChild));
    }
    if let Some(reply) = crate::iconic::show(ctx, API, hwnd, command.0)? {
        return Ok(reply);
    }
    if let Some(reply) = super::quiet::show(ctx, API, hwnd, command.0)? {
        return Ok(reply);
    }
    let window = own_window(ctx, API, hwnd.0)?;
    let framed = window.window != window.client();
    let again = command.0 == SW_SHOW || command.0 == SW_SHOWDEFAULT && framed && !ctx.dll().bars.has(hwnd);
    if again && !window.visible() && ctx.dll().desktop.activation.active() == Some(hwnd) {
        return show_active(ctx, hwnd);
    }
    if framed {
        return show_framed(ctx, hwnd, command.0);
    }
    let (visible, rect) = (window.visible(), window.window);
    match (visible, command.0) {
        (true, SW_SHOW) => return Ok(Reply::Return(WAS_VISIBLE)),
        (false, SW_SHOW | SW_SHOWNORMAL) => {}
        (true, SW_SHOWNORMAL) => return Err(unsupported(API, User32Case::ShowNormalVisible)),
        (_, _) => return Err(unsupported(API, User32Case::OtherShowCommand)),
    }
    if !ctx.dll().desktop.activation.focused() {
        return Err(unsupported(API, User32Case::ShowForegroundElsewhere));
    }
    let handle = hwnd;
    let previous = take_activation(ctx, API, handle)?;
    let size = [rect.left, rect.top, rect.right.wrapping_sub(rect.left), rect.bottom.wrapping_sub(rect.top)];
    let pos = |rect, flags| Param::Pos(WindowPos { hwnd: handle, after: 0, rect, flags });
    let send = |message, wparam, lparam| Step::Send(Send { hwnd: handle, message, wparam, lparam, check: Check::Nothing });
    let steps = vec![
        Step::Send(Send { hwnd: handle, message: WM_SHOWWINDOW, wparam: Param::Value(1), lparam: Param::Value(0), check: Check::Succeed }),
        send(WM_WINDOWPOSCHANGING, Param::Value(0), pos([0; 4], SWP_SHOW)),
        Step::Effect(Effect::Show(handle)),
        send(WM_WINDOWPOSCHANGING, Param::Value(0), pos([0; 4], input::SWP_ZORDER)),
        Step::Effect(Effect::Activate(handle)),
        send(WM_ACTIVATEAPP, Param::Value(1), Param::Value(previous)),
        send(WM_NCACTIVATE, Param::Value(1), Param::Value(0)),
        send(WM_ACTIVATE, Param::Value(1), Param::Value(0)),
        Step::FocusBeforePaint(handle),
        Step::Send(Send { hwnd: handle, message: WM_NCPAINT, wparam: Param::Value(1), lparam: Param::Value(0), check: Check::FramePainted(handle) }),
        Step::Send(Send { hwnd: handle, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(handle) }),
        send(WM_WINDOWPOSCHANGED, Param::Value(0), pos(size, SWP_SHOWN)),
        Step::Effect(Effect::Arranged),
    ];
    seq::run(ctx, at.thread, steps, Done::Value(0))
}

/// 隠れた枠つきのウィンドウを見せるときの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FramedShow {
    /// メニューの行があり、WM_SIZE と WM_MOVE をまだ送っていない (guest/showframed.golden の列)。
    MenuBar,
    /// メニューの行が無く、WM_SIZE と WM_MOVE を作ったときに送った大きさ 0 のポップアップ (guest/showpopcap.golden の列)。
    EmptyPopup,
    /// メニューの行があり、WM_SIZE と WM_MOVE を送った後 (測っていない)。
    AfterSizeMove,
    /// メニューの行が無く、WM_SIZE と WM_MOVE をまだ送っていない (guest/showplain.golden の列: MenuBar から WM_UAHINITMENU を除いたもの)。
    WithoutMenuBar,
    /// メニューの行が無く、WM_SIZE と WM_MOVE を作ったときに送った大きさのあるポップアップ (guest/showpoparea.golden の列)。
    PopupWithArea,
}

/// 枠つきのウィンドウを見せる呼び出しがすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FramedCall {
    /// SW_SHOWDEFAULT と、大きさ 0 のポップアップへの SW_SHOW で、前面のアプリの後ろに見せる。
    Behind,
    /// SW_SHOW で、前面に見せる。
    Front,
    /// もう見えている: 何も送らない。
    Already,
}

/// 枠つきのウィンドウの見え方 `visible`・形 `shape` と、表示の指定 `command` から、すること。
///
/// # 契約
/// - 拒む: 測っていない組は [`User32Case`] — 見えるウィンドウへの SW_SHOW の他の指定 (大きさ 0 のポップアップへの SW_RESTORE と、大きさのあるメニューの行の無いウィンドウへの SW_SHOWNORMAL と、WM_SIZE と WM_MOVE をまだ送っていないメニューの行の無いウィンドウへの SW_SHOWDEFAULT は可)、隠れたウィンドウへの SW_RESTORE、WM_SIZE と WM_MOVE を送った後のメニューの行のあるウィンドウ、SW_SHOWDEFAULT で見せる大きさのあるポップアップ、SW_SHOW で見せるそれ以外の形、他の指定
/// - 後: 見えるウィンドウへの SW_SHOW と見える大きさ 0 のポップアップへの SW_RESTORE と、見える大きさのあるメニューの行の無いウィンドウへの SW_RESTORE と SW_SHOWDEFAULT (guest/showcmds.golden) と、WM_SIZE と WM_MOVE を送ったメニューの行の無い見えるウィンドウへの SW_SHOWNORMAL と、まだ送っていないメニューの行の無い見えるウィンドウ (SetWindowPos で見せたもの) への SW_SHOWDEFAULT は `Already` (guest/showrestore.golden・showagain.golden・shownormal.golden・unitywin.golden)、見えるメニューの行の無い大きさのあるウィンドウへの SW_SHOWNOACTIVATE は `Already` (guest/showna.golden)、隠れた大きさのあるポップアップと、WM_SIZE と WM_MOVE をまだ送っていないメニューの行の無いウィンドウへの SW_SHOW と、後のウィンドウへの SW_SHOWNORMAL (guest/shownormal.golden) は `Front`、隠れた大きさ 0 のポップアップへの SW_SHOW (guest/createvis.golden) と他の測った形への SW_SHOWDEFAULT は `Behind` @test(sake::guests showrestore::the_default_host_matches_windows) @test(sake::guests showagain::the_default_host_matches_windows) @test(sake::guests createvis::the_default_host_matches_windows) @test(sake::guests showpoparea::the_default_host_matches_windows) @test(sake::guests showmoved::the_default_host_matches_windows) @test(sake::guests shownormal::the_default_host_matches_windows) @test(sake::guests showna::the_default_host_matches_windows) @kani(user_framed_call)
const fn framed_call(visible: bool, shape: FramedShow, command: u32) -> Result<FramedCall, User32Case> {
    match (visible, shape, command) {
        (true, _, SW_SHOW) | (true, FramedShow::EmptyPopup, SW_RESTORE) | (true, FramedShow::PopupWithArea, SW_SHOWNORMAL | SW_RESTORE | SW_SHOWDEFAULT) | (true, FramedShow::WithoutMenuBar, SW_SHOWDEFAULT) | (true, FramedShow::PopupWithArea | FramedShow::WithoutMenuBar, SW_SHOWNOACTIVATE) => Ok(FramedCall::Already),
        (true, _, SW_RESTORE) => Err(User32Case::RestoreOtherFramed),
        (false, _, SW_RESTORE) => Err(User32Case::RestoreHiddenFramed),
        (true, _, SW_SHOWDEFAULT) => Err(User32Case::ShowVisibleFramed),
        (false, FramedShow::PopupWithArea | FramedShow::WithoutMenuBar, SW_SHOW) | (false, FramedShow::WithoutMenuBar, SW_SHOWNORMAL) => Ok(FramedCall::Front),
        (false, FramedShow::PopupWithArea, SW_SHOWDEFAULT) => Err(User32Case::ShowFramedPopupWithArea),
        (false, FramedShow::AfterSizeMove, SW_SHOWDEFAULT) => Err(User32Case::ShowFramedAfterSizeMove),
        (false, FramedShow::EmptyPopup, SW_SHOW | SW_SHOWDEFAULT) | (false, FramedShow::MenuBar | FramedShow::WithoutMenuBar, SW_SHOWDEFAULT) => Ok(FramedCall::Behind),
        (_, _, _) => Err(User32Case::OtherShowForFramed),
    }
}

/// 見せるウィンドウの形を決めるもの。
#[derive(Clone, Copy, Debug)]
pub struct Framed {
    /// メニューの行がある。
    pub menu: bool,
    /// WM_SIZE と WM_MOVE をまだ送っていない。
    pub size_pending: bool,
    /// 大きさが 0。
    pub empty: bool,
}

/// メニューの行の有無・WM_SIZE と WM_MOVE をまだ送っていないか・大きさが 0 かから、見せるときの形。
///
/// # 契約
/// - 後: メニューの行があれば送っていないかで MenuBar か AfterSizeMove、無ければ送っていなければ WithoutMenuBar、送っていれば大きさ 0 なら EmptyPopup で他は PopupWithArea @test(sake::guests showframed::the_default_host_matches_windows) @test(sake::guests showpopcap::the_default_host_matches_windows) @kani(user_framed_show)
#[must_use]
pub const fn framed_show(Framed { menu, size_pending, empty }: Framed) -> FramedShow {
    match (menu, size_pending, empty) {
        (true, true, _) => FramedShow::MenuBar,
        (true, false, _) => FramedShow::AfterSizeMove,
        (false, true, _) => FramedShow::WithoutMenuBar,
        (false, false, true) => FramedShow::EmptyPopup,
        (false, false, false) => FramedShow::PopupWithArea,
    }
}

/// 枠とメニューの行のある隠れた重なるウィンドウを SW_SHOWDEFAULT で見せる (NScripter の WinMain)。Windows 実機
/// (guest/showframed.golden、他のアプリが前面) の順: WM_SHOWWINDOW、(最後のエラーを 0 に)、WM_WINDOWPOSCHANGING
/// (SWP_SHOWWINDOW)、Z 順の WM_WINDOWPOSCHANGING、前面にしない活性化 (WM_ACTIVATEAPP・WM_NCACTIVATE (0)・WM_ACTIVATE・
/// フォーカス)、WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED、WM_UAHINITMENU、まだ送っていない WM_SIZE と WM_MOVE。
/// Z 順の後ろの窓はどれも他のアプリのウィンドウ。DWM の WM_DWMNCRENDERINGCHANGED (1) は作ったときに投函してある
/// (guest/movewin.golden)。
/// ウィンドウは前面のアプリのウィンドウの後ろに出るので、カーソルの下のウィンドウは変わらず、マウスのメッセージは
/// 作らない (Windows 実機: 画面の中央のカーソルがウィンドウの長方形の内でも WM_SETCURSOR・WM_MOUSEMOVE が来ない)。
///
/// # 契約
/// - 前: `hwnd` は呼んだスレッドの枠つきのウィンドウ @caller
/// - 拒む: 隠れた持ち主つきのウィンドウへの SW_SHOWNORMAL ([`crate::form::show`]) と SW_SHOWDEFAULT の他の指定、[`framed_call`] の拒む組、他のアプリが前面でないか活性のウィンドウがあるとき、kome の失敗なら `End`
/// - 後: 隠れた持ち主つきのウィンドウへの SW_SHOWNORMAL は [`crate::form::show`]。見えるウィンドウへの SW_SHOW と、活性の見えるウィンドウへの SW_SHOWNORMAL (他のアプリが前面でも前面にせず、最後のエラーも変えない、guest/bgiwin.golden の show・guest/formshow.golden の form.show.again) は何も送らず前から見えていたと返す。他の SW_SHOW は前面に、SW_SHOWDEFAULT は前面のアプリの後ろに見せる上の順の列 (WM_SIZE と WM_MOVE を作ったときに送った大きさの無いメニューの行の無いポップアップは WM_NCPAINT・WM_ERASEBKGND・WM_UAHINITMENU・WM_SIZE・WM_MOVE を除いた列、まだ送っていないメニューの行の無いウィンドウは WM_UAHINITMENU を除いた列) を始めて 0 (前は隠れていた) を返す @test(sake::guests bgiwin::the_default_host_matches_windows) @test(sake::guests showframed::the_default_host_matches_windows) @test(sake::guests showpopcap::the_default_host_matches_windows) @test(sake::guests showplain::the_default_host_matches_windows) @test(sake::guests showpoparea::the_default_host_matches_windows) @test(sake::guests showmoved::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
fn show_framed(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, command: u32) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "ShowWindow";
    let window = ctx.dll().window(handle.0).ok_or(state("見せるウィンドウが無い"))?;
    if !window.visible() && let crate::Family::Owned { owner } = window.family {
        match command {
            SW_SHOWNORMAL => return crate::form::show(ctx, handle, owner),
            SW_SHOWDEFAULT => {}
            _ => return Err(unsupported(API, User32Case::OtherShowForFramed)),
        }
    }
    if command == super::maximize::SW_MAXIMIZE && !window.visible() {
        return super::maximize::show(ctx, handle);
    }
    if command == super::maximize::SW_MAXIMIZE && let crate::Family::Owned { owner } = window.family {
        return super::maximize::popup(ctx, handle, owner);
    }
    let (width, height) = window.window.size();
    let shape = framed_show(Framed { menu: ctx.dll().bars.has(handle), size_pending: ctx.dll().marks.size_pending(handle), empty: width == 0 && height == 0 });
    if window.visible() && command == SW_SHOWNORMAL && ctx.dll().desktop.activation.focused() && ctx.dll().desktop.activation.active() == Some(handle) {
        return Ok(Reply::Return(WAS_VISIBLE));
    }
    let place = match framed_call(window.visible(), shape, command).map_err(|case| unsupported(API, case))? {
        FramedCall::Already => return Ok(Reply::Return(WAS_VISIBLE)),
        FramedCall::Front => Place::Front,
        FramedCall::Behind => Place::Behind,
    };
    if !ctx.dll().desktop.activation.other_app_front() {
        return Err(unsupported(API, User32Case::ShowFramedForegroundElsewhere));
    }
    let menu_bar = ctx.dll().bars.has(handle);
    let size_pending = ctx.dll().marks.size_pending(handle);
    let client = window.client();
    ctx.dll_mut().marks.set_size_pending(handle, false);
    let mut steps = if shape == FramedShow::EmptyPopup {
        empty_popup_steps(handle)
    } else {
        framed_steps(handle, place, Painted::Frame)
    };
    // メニューの行があれば WM_WINDOWPOSCHANGED の後に WM_UAHINITMENU を送る (guest/showframed.golden)。無ければ送らない
    // (guest/showplain.golden)。
    steps.extend(menu_bar.then(|| crate::menu::init::init_step(handle)));
    // ポップアップの WM_SIZE と WM_MOVE は作ったときに送ってある。重なるウィンドウは、隠れている間に動かして送っていても、
    // 初めて見せるときにもう一度送る (guest/showmoved.golden)。
    if size_pending {
        steps.extend(size_and_move(handle, client));
    }
    if place == Place::Front {
        steps.push(Step::Effect(Effect::Arranged));
    }
    seq::run(ctx, at.thread, steps, Done::Value(0))
}

/// 見せるときに描くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Painted {
    /// 枠と背景 (WM_NCPAINT と WM_ERASEBKGND)。
    Frame,
    /// 大きさが無いので何も描かない。
    Nothing,
}

/// 隠れた枠つきのウィンドウを見せる、どの形にも共通の段 (WM_SHOWWINDOW から WM_WINDOWPOSCHANGED まで)。
///
/// # 契約
/// - 後: WM_SHOWWINDOW・(最後のエラーを 0 に)・WM_WINDOWPOSCHANGING・活性化 ([`input::activated_steps`])・`painted` の描く段・WM_WINDOWPOSCHANGED @test(sake::guests showframed::the_default_host_matches_windows) @test(sake::guests showpopcap::the_default_host_matches_windows) @test(sake::guests showpoparea::the_default_host_matches_windows)
fn framed_steps(handle: Hwnd, place: Place, painted: Painted) -> Vec<Step> {
    let pos = |flags| Param::Pos(WindowPos { hwnd: handle, after: OTHER_APP_WINDOW, rect: [0; 4], flags });
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd: handle, message, wparam, lparam, check });
    let focused = match painted {
        Painted::Frame => Focused::BeforePaint,
        Painted::Nothing => Focused::Settled,
    };
    let mut steps = vec![
        send(WM_SHOWWINDOW, Param::Value(1), Param::Value(0), Check::Nothing),
        Step::Succeed,
        send(WM_WINDOWPOSCHANGING, Param::Value(0), pos(SWP_SHOW), Check::Nothing),
        Step::Effect(Effect::Show(handle)),
    ];
    steps.extend(input::activated_steps(handle, place, focused));
    match painted {
        Painted::Frame => steps.extend([
            send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::FramePainted(handle)),
            send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
        ]),
        Painted::Nothing => {}
    }
    steps.push(send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: SWP_SHOWN }, Check::Nothing));
    steps
}

/// 大きさの無いメニューの無い隠れたポップアップ `handle` を前面にせずに見せる段 (他のアプリが前面で、活性のウィンドウが無い
/// か他のプロセスのものであるとき)。描く所が
/// 無いので WM_NCPAINT・WM_ERASEBKGND を送らず、WM_SIZE と WM_MOVE は作ったときに送ってある。Windows 実機
/// (guest/showpopcap.golden の SW_SHOWDEFAULT、guest/createvis.golden の SW_SHOW と WS_VISIBLE で作るとき) の順:
/// WM_SHOWWINDOW、(最後のエラーを 0 に)、WM_WINDOWPOSCHANGING (SWP_SHOWWINDOW)、Z 順の WM_WINDOWPOSCHANGING、前面にしない
/// 活性化 (WM_ACTIVATEAPP・WM_NCACTIVATE (0)・WM_ACTIVATE・フォーカス)、WM_WINDOWPOSCHANGED。
///
/// # 契約
/// - 後: 上の順の段 @test(sake::guests showpopcap::the_default_host_matches_windows) @test(sake::guests createvis::the_default_host_matches_windows) @test(sake::guests fgchain::the_default_host_matches_windows)
pub(crate) fn empty_popup_steps(handle: Hwnd) -> Vec<Step> {
    framed_steps(handle, Place::Behind, Painted::Nothing)
}

/// 他のアプリのウィンドウのハンドル (前面でない活性のウィンドウがあるときの前面のウィンドウと、
/// Z 順でその前にあるウィンドウ。sake のウィンドウの番号は偶数なので、奇数のこの値と重ならない)。
pub(crate) const OTHER_APP_WINDOW: u32 = 0x0001_0001;

/// 呼んだスレッドの待ち行列が見たキーの状態 (押した印と切り替えの印)。待ち行列が無ければ 0。
#[flux_rs::spec(fn(&mut Ctx<User>, (VirtualKey,)) -> Result<Reply, End>)]
pub(crate) fn get_key_state(ctx: &mut Ctx<'_, '_, User>, (vk,): (VirtualKey,)) -> Result<Reply, End> {
    let at = ctx.at();
    let vk = u8::try_from(vk.0).map_err(|_| unsupported("GetKeyState", InputCase::VirtualKeyAbove255))?;
    let value = ctx.dll().queues.get(&at.thread).map(|queue| queue.keys.key_state(Vk(vk))).absent(Absent::NotFound, 0);
    Ok(Reply::Return(value))
}

/// 今のキーの状態と、前に尋ねてから押されたかの印。その印は消す。
#[flux_rs::spec(fn(&mut Ctx<User>, (VirtualKey,)) -> Result<Reply, End>)]
pub(crate) fn get_async_key_state(ctx: &mut Ctx<'_, '_, User>, (vk,): (VirtualKey,)) -> Result<Reply, End> {
    let vk = u8::try_from(vk.0).map_err(|_| unsupported("GetAsyncKeyState", InputCase::VirtualKeyAbove255))?;
    Ok(Reply::Return(ctx.dll_mut().desktop.keys.async_state(Vk(vk))))
}

/// # 契約
/// - 拒む: [`translate`] の拒むもの。MSG を読めなければ access violation
/// - 後: [`translate`] と同じ @test(the_input_scenario_matches_windows)
/// - 失敗: 変えうる ctx — MSG を読むために借りた後で [`translate`] が止まる
#[flux_rs::spec(fn(&mut Ctx<User>, (MsgAt,)) -> Result<Reply, End>)]
pub(crate) fn translate_message(ctx: &mut Ctx<'_, '_, User>, (msg,): (MsgAt,)) -> Result<Reply, End> {
    match read_msg(ctx, msg)? {
        Ok(message) => Ok(Reply::Return(translate(ctx, message)?)),
        Err(reply) => Ok(reply),
    }
}

/// 押したキーのメッセージの文字を積む (TranslateMessage と IsDialogMessageA)。
///
/// # 契約
/// - 拒む: Alt でないキーの WM_SYSKEYDOWN・WM_SYSKEYUP、256 以上の仮想キー、ASCII 以外の文字なら `End`
/// - 後: WM_KEYUP なら TRUE、WM_KEYDOWN 以外なら FALSE。WM_KEYDOWN なら US 配列の文字 (VK_PACKET なら送られた文字) の WM_CHAR を積んで TRUE @test(the_input_scenario_matches_windows) @test(sake::guests dlgspy::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 呼んだスレッドの待ち行列を作った後で拒む
#[flux_rs::spec(fn(&mut Ctx<User>, Message) -> Result<u32, End>)]
pub(crate) fn translate(ctx: &mut Ctx<'_, '_, User>, typed @ Message { message, .. }: Message) -> Result<u32, End> {
    const API: &str = "TranslateMessage";
    let at = ctx.at();
    match message {
        WM_KEYUP => return Ok(TRUE),
        // Alt だけの押し離しは文字にならず、TRUE (guest/menubar.golden)。
        WM_SYSKEYDOWN | WM_SYSKEYUP if typed.wparam == u64::from(VK_MENU.0) => return Ok(TRUE),
        WM_SYSKEYDOWN | WM_SYSKEYUP => return Err(unsupported(API, User32Case::SysKeyMessage)),
        WM_KEYDOWN => {}
        _ => return Ok(FALSE),
    }
    let wparam = crate::message::words(API, typed)?.wparam;
    crate::msg::ensure_queue_in(ctx, at.thread)?;
    let queue = crate::msg::queue(ctx.dll_mut(), at.thread)?;
    let unit = if wparam == u32::from(VK_PACKET.0) {
        Some(queue.packet)
    } else {
        let vk = u8::try_from(wparam).map_err(|_| unsupported(API, InputCase::VirtualKeyAbove255))?;
        us_char(Vk(vk), &queue.keys).map(u16::from)
    };
    if let Some(unit) = unit {
        if unit > 0x7F {
            return Err(unsupported(API, User32Case::NonAsciiCodePageChar));
        }
        let (user, _, env) = ctx.parts();
        post(user, env, at.thread, Message { message: WM_CHAR, wparam: u64::from(unit), ..typed })?;
    }
    Ok(TRUE)
}

