//! 表示・活性化・フォーカス・カーソル・キーの状態・入力の関数。
//!
//! Windows 実機 (guest/input.golden) の順: 隠れたポップアップを見せると WM_SHOWWINDOW、
//! WM_WINDOWPOSCHANGING (SWP_SHOWWINDOW)、Z 順の WM_WINDOWPOSCHANGING、活性化 (WM_ACTIVATEAPP・
//! WM_NCACTIVATE・WM_ACTIVATE・フォーカス)、WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED を送り、
//! 0 を返す。見えるウィンドウへの SW_SHOW は何も送らず 0x18 を返す。

#[cfg(kani)]
mod proofs;

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::guest::Va;
use crate::win::user32::api::{WM_MOVE, WM_SIZE};
use crate::win::user32::defproc::SIZE_RESTORED;
use crate::win::user32::input::{self, OTHER_APP_THREAD, WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, activation_steps, deactivation_steps, deliver, point_lparam};
use crate::win::user32::menu::{INIT_RESULT, WM_UAHINITMENU};
use crate::win::user32::input::keys::{VK_PACKET, us_char};
use crate::win::user32::msg::{post, read_msg};
use crate::win::user32::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::win::user32::{Hwnd, Message, Point};
use crate::end::End;
use crate::host::{Button, InputEvent, Scan, Vk};
use crate::win::api::{FALSE, TRUE, unsupported};
use crate::win::error::WinError;
use crate::win::{Reply, state};

/// SW_HIDE・SW_SHOWNORMAL・SW_SHOW・SW_SHOWDEFAULT。
const SW_HIDE: u32 = 0;
const SW_SHOWNORMAL: u32 = 1;
const SW_SHOW: u32 = 5;
const SW_SHOWDEFAULT: u32 = 10;
/// 見えるウィンドウへの ShowWindow の結果 (Windows 実機)。
pub(in crate::win::user32) const WAS_VISIBLE: u32 = 0x18;
/// WM_SHOWWINDOW・WM_NCPAINT・WM_ERASEBKGND。
pub(in crate::win::user32) const WM_SHOWWINDOW: u32 = 0x0018;
pub(in crate::win::user32) const WM_NCPAINT: u32 = 0x0085;
const WM_ERASEBKGND: u32 = 0x0014;
/// 見せるときの SWP の組 (SWP_SHOWWINDOW・SWP_NOSIZE・SWP_NOMOVE)。
pub(in crate::win::user32) const SWP_SHOW: u32 = 0x0043;
/// 見せ終えたときの WM_WINDOWPOSCHANGED の組 (Windows 実機)。
pub(in crate::win::user32) const SWP_SHOWN: u32 = 0x1000_1843;
/// WM_KEYDOWN・WM_KEYUP・WM_CHAR・WM_SYSKEYDOWN・WM_SYSKEYUP。
const WM_KEYDOWN: u32 = 0x0100;
const WM_KEYUP: u32 = 0x0101;
const WM_CHAR: u32 = 0x0102;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_SYSKEYUP: u32 = 0x0105;
/// INPUT の大きさ。
const INPUT_LEN: u32 = 28;
/// 一度の SendInput の INPUT の数の上限。
const INPUT_LIMIT: u32 = 1024;
/// INPUT_MOUSE・INPUT_KEYBOARD。
const INPUT_MOUSE: u32 = 0;
const INPUT_KEYBOARD: u32 = 1;
/// KEYEVENTF_*。
const KEYEVENTF_EXTENDEDKEY: u32 = 0x0001;
const KEYEVENTF_KEYUP: u32 = 0x0002;
const KEYEVENTF_UNICODE: u32 = 0x0004;
/// 扱う MOUSEEVENTF_* (ボタンとホイール) と、その出来事。
const MOUSE_FLAGS: [(u32, Option<(Button, bool)>); 7] = [
    (0x0002, Some((Button::Left, true))),
    (0x0004, Some((Button::Left, false))),
    (0x0008, Some((Button::Right, true))),
    (0x0010, Some((Button::Right, false))),
    (0x0020, Some((Button::Middle, true))),
    (0x0040, Some((Button::Middle, false))),
    (0x0800, None),
];

/// 呼んだスレッドの、見えるか隠れたウィンドウ。
///
/// # 契約
/// - 拒む: 無いウィンドウか、別のスレッドのウィンドウなら `End`
/// - 後: 呼んだスレッドの、見えるか隠れたそのウィンドウ
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<User>, &str, u32) -> Result<&crate::win::user32::Window, End>)]
fn own_window<'w>(ctx: &'w Ctx<'_, '_, User>, api: &'static str, hwnd: u32) -> Result<&'w crate::win::user32::Window, End> {
    let at = ctx.at();
    let window = ctx.dll().window(hwnd).ok_or_else(|| unsupported(api, User32Case::MissingWindow))?;
    if window.thread != at.thread {
        return Err(unsupported(api, User32Case::OtherThreadsWindow));
    }
    Ok(window)
}

/// 活性のウィンドウが別のスレッドのものなら、それを非活性にする (そのスレッドへ積む)。前に活性
/// だったスレッドの番号 (無ければ他のアプリ)。
///
/// # 契約
/// - 拒む: 隠れたまま活性のウィンドウを見せるか、同じスレッドの別のウィンドウからの活性化なら `End`。スレッドかウィンドウの状態が無ければ内部の不変条件の違反
/// - 後: 活性のウィンドウが無ければ他のアプリの番号。あれば活性を外し、そのウィンドウへ非活性化の列を積んで、前に活性だったスレッドの番号を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 活性を外した後で列を積む途中で止まる
/// - 順序: 活性を外してから非活性化の列を積む
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd) -> Result<u32, End>)]
pub(in crate::win::user32) fn take_activation(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd) -> Result<u32, End> {
    let at = ctx.at();
    let own = ctx.core().threads.get(&at.thread).map(|entry| entry.id).ok_or(state("スレッドの状態が無い"))?;
    let Some(active) = ctx.dll().desktop.active else { return Ok(OTHER_APP_THREAD) };
    let thread = ctx.dll().window(active.0).ok_or(state("活性のウィンドウが無い"))?.thread;
    if thread == at.thread && active == hwnd {
        return Err(unsupported(api, User32Case::ShowActiveHidden));
    }
    if thread == at.thread {
        return Err(unsupported(api, User32Case::ActivateFromSameThreadWindow));
    }
    let previous = ctx.core().threads.get(&thread).map(|entry| entry.id).ok_or(state("スレッドの状態が無い"))?;
    ctx.dll_mut().desktop.active = None;
    ctx.dll_mut().desktop.behind = false;
    let (user, core, env) = ctx.parts();
    deliver(user, core.process, env, active, deactivation_steps(active, own))?;
    Ok(previous)
}

/// # 契約
/// - 拒む: 呼んだスレッドのウィンドウでない、[`show_framed`] の拒む枠つきのウィンドウ、見えるウィンドウへの SW_SHOWNORMAL、SW_SHOW・SW_SHOWNORMAL 以外、他のアプリが前面のときなら `End`
/// - 後: 隠れたウィンドウへの SW_HIDE は何も送らず FALSE。隠れた枠つきのウィンドウは [`show_framed`]。見えるウィンドウへの SW_SHOW なら前から見えていたと返す。隠れていれば前の活性を外し、WM_SHOWWINDOW から WM_WINDOWPOSCHANGED までの Windows と同じ順の列を始める
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の活性を外した後で列を始める途中で止まる
/// - 順序: 前の活性を外してから、見せる・活性にする・描く列を Windows と同じ順で送る
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn show_window(ctx: &mut Ctx<'_, '_, User>, (hwnd, command): (u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "ShowWindow";
    // 見えないダイアログの中の WS_VISIBLE のコントロールを隠す (Windows 実機 guest/richedit.golden の hide.edit)。
    own_window(ctx, API, hwnd)?;
    if command == SW_HIDE && let Some(control) = crate::win::user32::control::own_control(ctx, Hwnd(hwnd))?
        && crate::win::user32::control::hide::hideable(ctx.dll(), control)
    {
        return Ok(Reply::Return(crate::win::user32::control::hide::hide(ctx, control, WAS_VISIBLE)?));
    }
    let window = own_window(ctx, API, hwnd)?;
    // 隠れたウィンドウを隠しても何も送らず、前は隠れていたと返す (SDL 1.2 は作った直後に隠す)。
    if !window.visible && command == SW_HIDE {
        return Ok(Reply::Return(FALSE));
    }
    if let (crate::win::user32::Family::Child { parent, .. }, &crate::win::user32::Role::Guest) = (window.family, &window.role) {
        return match (window.visible, command) {
            (true, SW_SHOW) => Ok(Reply::Return(WAS_VISIBLE)),
            (true, SW_HIDE) => crate::win::user32::child::hide(ctx, Hwnd(hwnd), parent),
            (false, SW_SHOW) => crate::win::user32::child::show(ctx, Hwnd(hwnd), parent),
            (_, _) => Err(unsupported(API, User32Case::OtherShowForChild)),
        };
    }
    if window.window != window.client {
        return show_framed(ctx, Hwnd(hwnd), command);
    }
    let (visible, rect) = (window.visible, window.window);
    match (visible, command) {
        (true, SW_SHOW) => return Ok(Reply::Return(WAS_VISIBLE)),
        (false, SW_SHOW | SW_SHOWNORMAL) => {}
        (true, SW_SHOWNORMAL) => return Err(unsupported(API, User32Case::ShowNormalVisible)),
        (_, _) => return Err(unsupported(API, User32Case::OtherShowCommand)),
    }
    if !ctx.dll().desktop.focused {
        return Err(unsupported(API, User32Case::ShowForegroundElsewhere));
    }
    let handle = Hwnd(hwnd);
    let previous = take_activation(ctx, API, handle)?;
    let size = [rect.left, rect.top, rect.right.wrapping_sub(rect.left), rect.bottom.wrapping_sub(rect.top)];
    let pos = |rect, flags| Param::Pos(WindowPos { hwnd: handle, after: 0, rect, flags });
    let send = |message, wparam, lparam| Step::Send(Send { hwnd: handle, message, wparam, lparam, check: Check::Nothing });
    let steps = vec![
        send(WM_SHOWWINDOW, Param::Value(1), Param::Value(0)),
        send(WM_WINDOWPOSCHANGING, Param::Value(0), pos([0; 4], SWP_SHOW)),
        Step::Effect(Effect::Show(handle)),
        send(WM_WINDOWPOSCHANGING, Param::Value(0), pos([0; 4], input::SWP_ZORDER)),
        Step::Effect(Effect::Activate(handle)),
        send(WM_ACTIVATEAPP, Param::Value(1), Param::Value(previous)),
        send(WM_NCACTIVATE, Param::Value(1), Param::Value(0)),
        send(WM_ACTIVATE, Param::Value(1), Param::Value(0)),
        Step::FocusIfNone(handle),
        send(WM_NCPAINT, Param::Value(1), Param::Value(0)),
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
    /// SW_SHOWDEFAULT で、前面のアプリの後ろに見せる。
    Behind,
    /// SW_SHOW で、前面に見せる。
    Front,
    /// もう見えている: 何も送らない。
    Already,
}

/// 枠つきのウィンドウの見え方 `visible`・形 `shape` と、表示の指定 `command` から、すること。
///
/// # 契約
/// - 拒む: 測っていない組は [`User32Case`] — 見えるウィンドウへの SW_SHOW の他の指定、WM_SIZE と WM_MOVE を送った後のメニューの行のあるウィンドウ、SW_SHOWDEFAULT で見せる大きさのあるポップアップ、SW_SHOW で見せるそれ以外の形、他の指定
/// - 後: 見えるウィンドウへの SW_SHOW は `Already`、隠れた大きさのあるポップアップへの SW_SHOW は `Front`、他の測った形への SW_SHOWDEFAULT は `Behind` @test(sake::guests showpoparea::the_default_host_matches_windows) @kani(user_framed_call)
///
/// 篩型で絞らない: 表示の指定はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(bool, FramedShow, u32) -> Result<FramedCall, User32Case>)]
const fn framed_call(visible: bool, shape: FramedShow, command: u32) -> Result<FramedCall, User32Case> {
    match (visible, shape, command) {
        (true, _, SW_SHOW) => Ok(FramedCall::Already),
        (true, _, SW_SHOWDEFAULT) => Err(User32Case::ShowVisibleFramed),
        (false, FramedShow::PopupWithArea, SW_SHOW) => Ok(FramedCall::Front),
        (false, FramedShow::PopupWithArea, SW_SHOWDEFAULT) => Err(User32Case::ShowFramedPopupWithArea),
        (false, FramedShow::AfterSizeMove, SW_SHOWDEFAULT) => Err(User32Case::ShowFramedAfterSizeMove),
        (false, FramedShow::MenuBar | FramedShow::EmptyPopup | FramedShow::WithoutMenuBar, SW_SHOWDEFAULT) => Ok(FramedCall::Behind),
        (_, _, _) => Err(User32Case::OtherShowForFramed),
    }
}

/// メニューの行の有無・WM_SIZE と WM_MOVE をまだ送っていないか・大きさが 0 かから、見せるときの形。
///
/// # 契約
/// - 後: メニューの行があれば送っていないかで MenuBar か AfterSizeMove、無ければ送っていなければ WithoutMenuBar、送っていれば大きさ 0 なら EmptyPopup で他は PopupWithArea @test(sake::guests showframed::the_default_host_matches_windows) @test(sake::guests showpopcap::the_default_host_matches_windows) @kani(user_framed_show)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(bool, bool, bool) -> FramedShow)]
#[must_use]
pub const fn framed_show(menu: bool, size_pending: bool, empty: bool) -> FramedShow {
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
/// - 拒む: 隠れた持ち主つきのウィンドウへの SW_SHOWNORMAL ([`crate::win::user32::form::show`]) と SW_SHOWDEFAULT の他の指定、[`framed_call`] の拒む組、他のアプリが前面でないか活性のウィンドウがあるとき、kome の失敗なら `End`
/// - 後: 見えるウィンドウへの SW_SHOW は前から見えていたと返し、隠れた大きさのあるポップアップへの SW_SHOW は [`show_popup_in_front`]。SW_SHOWDEFAULT は上の順の列 (WM_SIZE と WM_MOVE を作ったときに送った大きさの無いメニューの行の無いポップアップは WM_NCPAINT・WM_ERASEBKGND・WM_UAHINITMENU・WM_SIZE・WM_MOVE を除いた列、まだ送っていないメニューの行の無いウィンドウは WM_UAHINITMENU を除いた列) を始めて 0 (前は隠れていた) を返す @test(sake::guests showframed::the_default_host_matches_windows) @test(sake::guests showpopcap::the_default_host_matches_windows) @test(sake::guests showplain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — WM_SIZE と WM_MOVE を送ったことにした後で列を始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
fn show_framed(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, command: u32) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "ShowWindow";
    let window = ctx.dll().window(handle.0).ok_or(state("見せるウィンドウが無い"))?;
    if !window.visible && let crate::win::user32::Family::Owned { owner } = window.family {
        match command {
            SW_SHOWNORMAL => return crate::win::user32::form::show(ctx, handle, owner),
            SW_SHOWDEFAULT => {}
            _ => return Err(unsupported(API, User32Case::OtherShowForFramed)),
        }
    }
    let (width, height) = window.window.size();
    let shape = framed_show(window.menu.is_some(), window.size_pending, width == 0 && height == 0);
    match framed_call(window.visible, shape, command).map_err(|case| unsupported(API, case))? {
        FramedCall::Already => return Ok(Reply::Return(WAS_VISIBLE)),
        FramedCall::Front => return show_popup_in_front(ctx, handle),
        FramedCall::Behind => {}
    }
    if !ctx.dll().desktop.focused || ctx.dll().desktop.active.is_some() {
        return Err(unsupported(API, User32Case::ShowFramedForegroundElsewhere));
    }
    let menu_bar = window.menu.is_some();
    let size_pending = window.size_pending;
    let client = window.client;
    let (width, height) = client.size();
    if let Some(window) = ctx.dll_mut().windows.get_mut(&handle) {
        window.size_pending = false;
    }
    if !menu_bar && !size_pending {
        // 大きさの無いポップアップ: 描く所が無いので WM_NCPAINT・WM_ERASEBKGND を送らず、WM_SIZE と WM_MOVE は作ったときに
        // 送ってある (Windows 実機 guest/showpopcap.golden)。
        return seq::run(ctx, at.thread, framed_steps(handle, Place::Behind, Painted::Nothing), Done::Value(0));
    }
    let mut steps = framed_steps(handle, Place::Behind, Painted::Frame);
    // メニューの行があれば WM_WINDOWPOSCHANGED の後に WM_UAHINITMENU を送る (guest/showframed.golden)。無ければ送らない
    // (guest/showplain.golden)。
    let menu = Send { hwnd: handle, message: WM_UAHINITMENU, wparam: Param::Value(0), lparam: Param::MenuInit(handle), check: Check::Equals(INIT_RESULT) };
    steps.extend(menu_bar.then_some(Step::Send(menu)));
    steps.push(Step::Send(Send::values(handle, WM_SIZE, SIZE_RESTORED, (height & 0xFFFF) << 16 | (width & 0xFFFF))));
    steps.push(Step::Send(Send::values(handle, WM_MOVE, 0, point_lparam(Point { x: client.left, y: client.top }))));
    seq::run(ctx, at.thread, steps, Done::Value(0))
}

/// 見せるウィンドウの置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// 前面のアプリのウィンドウの後ろで活性になる。
    Behind,
    /// 前面で活性になる。
    Front,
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
/// - 後: WM_SHOWWINDOW・(最後のエラーを 0 に)・WM_WINDOWPOSCHANGING を二つ・活性化 (WM_NCACTIVATE の値は前面なら 1)・`painted` の描く段・WM_WINDOWPOSCHANGED @test(sake::guests showframed::the_default_host_matches_windows) @test(sake::guests showpopcap::the_default_host_matches_windows) @test(sake::guests showpoparea::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルと列挙はどの値でも (段を並べるだけ)
#[flux_rs::spec(fn(Hwnd, Place, Painted) -> Vec<Step>)]
fn framed_steps(handle: Hwnd, place: Place, painted: Painted) -> Vec<Step> {
    let pos = |flags| Param::Pos(WindowPos { hwnd: handle, after: OTHER_APP_WINDOW, rect: [0; 4], flags });
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd: handle, message, wparam, lparam, check });
    let (activate, active) = match place {
        Place::Behind => (Effect::ActivateBehind(handle), 0),
        Place::Front => (Effect::Activate(handle), 1),
    };
    let mut steps = vec![
        send(WM_SHOWWINDOW, Param::Value(1), Param::Value(0), Check::Nothing),
        Step::Succeed,
        send(WM_WINDOWPOSCHANGING, Param::Value(0), pos(SWP_SHOW), Check::Nothing),
        Step::Effect(Effect::Show(handle)),
        send(WM_WINDOWPOSCHANGING, Param::Value(0), pos(input::SWP_ZORDER), Check::Nothing),
        Step::Effect(activate),
        send(WM_ACTIVATEAPP, Param::Value(1), Param::Value(OTHER_APP_THREAD), Check::Nothing),
        send(WM_NCACTIVATE, Param::Value(active), Param::Value(0), Check::Nothing),
        send(WM_ACTIVATE, Param::Value(1), Param::Value(0), Check::Nothing),
        Step::FocusIfNone(handle),
    ];
    match painted {
        Painted::Frame => steps.extend([
            send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing),
            send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
        ]),
        Painted::Nothing => {}
    }
    steps.push(send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: SWP_SHOWN, since: None }, Check::Nothing));
    steps
}

/// 大きさのある題名つきの隠れたポップアップを SW_SHOW で前面に見せる (体験版 7766)。Windows 実機
/// (guest/showpoparea.golden) の順: WM_SHOWWINDOW、(最後のエラーを 0 に)、WM_WINDOWPOSCHANGING (SWP_SHOWWINDOW)、
/// Z 順の WM_WINDOWPOSCHANGING、前面の活性化 (WM_ACTIVATEAPP・WM_NCACTIVATE (1)・WM_ACTIVATE・フォーカス)、WM_NCPAINT、
/// WM_ERASEBKGND、WM_WINDOWPOSCHANGED。WM_SIZE と WM_MOVE は作ったときに送ってあるので送らない。
///
/// # 契約
/// - 前: `handle` は呼んだスレッドの隠れたウィンドウ @caller
/// - 拒む: 他のアプリが前面か、活性のウィンドウがあるとき (測っていない)、kome の失敗なら `End`
/// - 後: 上の順の列を始めて 0 (前は隠れていた) を返す @test(sake::guests showpoparea::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<Reply, End>)]
fn show_popup_in_front(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd) -> Result<Reply, End> {
    if !ctx.dll().desktop.focused || ctx.dll().desktop.active.is_some() {
        return Err(unsupported("ShowWindow", User32Case::ShowFramedForegroundElsewhere));
    }
    let mut steps = framed_steps(handle, Place::Front, Painted::Frame);
    steps.push(Step::Effect(Effect::Arranged));
    seq::run(ctx, ctx.thread(), steps, Done::Value(0))
}

/// # 契約
/// - 拒む: 呼んだスレッドのウィンドウでない、隠れたウィンドウ、他のアプリが前面のとき、活性のウィンドウが無いときなら `End`
/// - 後: もう活性なら TRUE。他は前の活性を外し、活性化の列を始めて TRUE を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の活性を外した後で列を作る途中で止まる
/// - 順序: 前の活性を外してから活性化の列を送る
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn set_foreground_window(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "SetForegroundWindow";
    let window = own_window(ctx, API, hwnd)?;
    if !window.visible {
        return Err(unsupported(API, User32Case::HiddenWindow));
    }
    if !ctx.dll().desktop.focused {
        return Err(unsupported(API, User32Case::ForegroundElsewhere));
    }
    let handle = Hwnd(hwnd);
    match ctx.dll().desktop.active {
        Some(active) if active == handle && ctx.dll().desktop.behind => {
            return seq::run(ctx, at.thread, foreground_steps(ctx.dll(), handle), Done::Value(TRUE));
        }
        Some(active) if active == handle => return Ok(Reply::Return(TRUE)),
        Some(_) => {}
        None => return Err(unsupported(API, User32Case::NoActiveWindow)),
    }
    let previous = take_activation(ctx, API, handle)?;
    let steps = activation_steps(ctx.dll(), handle, previous)?;
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}

/// 前面でない活性のウィンドウ `hwnd` を前面にする段 (Windows 実機 guest/sdlwindow.golden:
/// WM_NCACTIVATE (1)、Z 順の WM_WINDOWPOSCHANGING、WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED)。もう一番前にある
/// WS_EX_TOPMOST のウィンドウの Z 順は変わらないので、描き直しと WM_WINDOWPOSCHANGED は無い (guest/dxclick.golden)。
///
/// # 契約
/// - 後: 前面にする効果と、Windows と同じ順に送る段 @test(the_sdlwindow_scenario_translated_matches_windows) @test(sake::guests dxclick::the_default_host_matches_windows)
pub(in crate::win::user32) fn foreground_steps(user: &User, hwnd: Hwnd) -> Vec<Step> {
    let send = |message, wparam, lparam| Step::Send(Send { hwnd, message, wparam, lparam, check: Check::Nothing });
    let mut steps = vec![
        Step::Effect(Effect::Foreground),
        send(WM_NCACTIVATE, Param::Value(1), Param::Value(0)),
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd, after: OTHER_APP_WINDOW, rect: [0; 4], flags: input::SWP_ZORDER })),
    ];
    if user.window(hwnd.0).is_none_or(|window| window.ex_style & crate::win::user32::place::WS_EX_TOPMOST == 0) {
        steps.extend([
            send(WM_NCPAINT, Param::Value(1), Param::Value(0)),
            Step::Send(Send { hwnd, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(hwnd) }),
            send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd, after: OTHER_APP_WINDOW, flags: input::SWP_ZORDER_CHANGED, since: None }),
            Step::Effect(Effect::Arranged),
        ]);
    }
    steps
}

/// 他のアプリのウィンドウのハンドル (前面でない活性のウィンドウがあるときの前面のウィンドウと、
/// Z 順でその前にあるウィンドウ。sake のウィンドウの番号は偶数なので、奇数のこの値と重ならない)。
pub(in crate::win::user32) const OTHER_APP_WINDOW: u32 = 0x0001_0001;

/// # 契約
/// - 拒む: ホストのウィンドウがフォーカスを持たないなら `End`
/// - 後: 活性のウィンドウ。それが無いか前面でなければ他のアプリのウィンドウ
/// - 変える: なし
/// - 失敗: 何も変えない
pub(in crate::win::user32) fn get_foreground_window(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    match (ctx.dll().desktop.focused, ctx.dll().desktop.active) {
        (true, Some(_)) if ctx.dll().desktop.behind => Ok(Reply::Return(OTHER_APP_WINDOW)),
        (true, Some(active)) => Ok(Reply::Return(active.0)),
        // まだ活性のウィンドウが無い: 前面は他のアプリのウィンドウ (Windows 実機 guest/sdlwindow.golden)。
        (true, None) => Ok(Reply::Return(OTHER_APP_WINDOW)),
        (false, _) => Err(unsupported("GetForegroundWindow", User32Case::OtherAppWindowForeground)),
    }
}

/// # 契約
/// - 拒む: NULL、呼んだスレッドのウィンドウでない、WS_DISABLED のウィンドウかその子孫、[`activate_hidden`] の拒むものなら `End`
/// - 後: もうフォーカスがあればそのハンドル。親を辿った先のウィンドウが活性ならフォーカスを移して前のフォーカスを返す列を、活性でなければ先に活性にする列を始める @test(sake::guests childnest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 呼んだスレッドの待ち行列を作った後で拒む
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn set_focus(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "SetFocus";
    if hwnd == 0 {
        return Err(unsupported(API, User32Case::NullFocus));
    }
    own_window(ctx, API, hwnd)?;
    let handle = Hwnd(hwnd);
    crate::win::user32::msg::ensure_queue_in(ctx, at.thread)?;
    let current = crate::win::user32::msg::queue(ctx.dll_mut(), at.thread)?.focus;
    match current {
        Some(focus) if focus == handle => Ok(Reply::Return(hwnd)),
        Some(_) | None => {
            let line = crate::win::user32::family::lineage(ctx.dll(), handle);
            if line.iter().any(|entry| ctx.dll().window(entry.0).is_some_and(|window| window.style & crate::win::user32::family::WS_DISABLED != 0)) {
                return Err(unsupported(API, User32Case::FocusDisabled));
            }
            let top = line.last().copied().unwrap_or(handle);
            if ctx.dll().desktop.active == Some(top) {
                return seq::refocus(ctx, at.thread, handle);
            }
            activate_hidden(ctx, top, handle)
        }
    }
}

/// 隠れた活性でないウィンドウ `top` を活性にしてから、その中の `focus` へフォーカスを移す (SetFocus)。
///
/// Windows 実機 (808) の順: 最後のエラーを 0 にし、WM_WINDOWPOSCHANGING (SWP_NOSIZE | SWP_NOMOVE、後ろは前面のアプリのウィンドウ)・
/// WM_ACTIVATEAPP・WM_NCACTIVATE・WM_ACTIVATE の後で `focus` へ移す。DefWindowProcA は WM_ACTIVATE で `top` へフォーカスを当てる
/// (`top` から `focus` へ移る) が、DefDlgProcA は当てない (フォーカスの無いところから移る。guest/dlgheld.golden)。`top` は
/// 作ったときから並びの先頭にいるので、WM_WINDOWPOSCHANGED は届かない。
///
/// # 契約
/// - 拒む: `top` か他のウィンドウが見えるか、他のアプリが前面か、[`take_activation`] の拒むものなら `End`
/// - 後: 上の列を始め、`focus` へ移す前のフォーカスを返す @test(sake::guests hidfocus::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の活性を外した後で列を始める途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd) -> Result<Reply, End>)]
fn activate_hidden(ctx: &mut Ctx<'_, '_, User>, top: Hwnd, focus: Hwnd) -> Result<Reply, End> {
    const API: &str = "SetFocus";
    if ctx.dll().windows.values().any(|window| crate::win::user32::family::listed(window.family) && window.visible) {
        return Err(unsupported(API, User32Case::InactiveAmongShown));
    }
    if !ctx.dll().desktop.focused {
        return Err(unsupported(API, User32Case::ShowForegroundElsewhere));
    }
    let previous = take_activation(ctx, API, top)?;
    let send = |message, wparam, lparam| Step::Send(Send { hwnd: top, message, wparam, lparam, check: Check::Nothing });
    let steps = vec![
        Step::Succeed,
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd: top, after: OTHER_APP_WINDOW, rect: [0; 4], flags: input::SWP_ZORDER })),
        Step::Effect(Effect::Activate(top)),
        send(WM_ACTIVATEAPP, Param::Value(1), Param::Value(previous)),
        send(WM_NCACTIVATE, Param::Value(1), Param::Value(0)),
        send(WM_ACTIVATE, Param::Value(1), Param::Value(0)),
    ];
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Refocus(focus))
}

/// # 契約
/// - 拒む: なし
/// - 後: 呼んだスレッドのフォーカスのウィンドウ。無ければ 0
/// - 変える: なし
pub(in crate::win::user32) fn get_focus(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    let at = ctx.at();
    let focus = ctx.dll().queues.get(&at.thread).and_then(|queue| queue.focus);
    Ok(Reply::Return(focus.map_or(0, |hwnd| hwnd.0)))
}

/// GetActiveWindow の答え: 活性のウィンドウ `active` を呼んだスレッドが作ったか (`own`)。
///
/// # 契約
/// - 後: 呼んだスレッドの活性のウィンドウのハンドル、他は NULL @test(sake::guests dxmenu::the_default_host_matches_windows) @kani(user_active_word)
///
/// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
#[flux_rs::spec(fn(Option<Hwnd>, bool) -> u32)]
pub(in crate::win::user32) const fn active_word(active: Option<Hwnd>, own: bool) -> u32 {
    match active {
        Some(hwnd) if own => hwnd.0,
        Some(_) | None => 0,
    }
}

/// # 契約
/// - 拒む: なし
/// - 後: 活性のウィンドウを呼んだスレッドが作っていればそのハンドル、他は NULL。最後のエラーは変えない @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(in crate::win::user32) fn get_active_window(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let active = ctx.dll().desktop.active;
    let own = active.is_some_and(|hwnd| ctx.dll().window(hwnd.0).is_some_and(|window| window.thread == thread));
    Ok(Reply::Return(active_word(active, own)))
}

/// # 契約
/// - 拒む: アプリのウィンドウの上で位置の変わらない呼び出しなら `End`
/// - 後: 位置が同じで下にウィンドウが無ければ何もしない。他はカーソルを動かして WM_MOUSEMOVE を積み、TRUE を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — カーソルを動かす途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn set_cursor_pos(ctx: &mut Ctx<'_, '_, User>, (x, y): (u32, u32)) -> Result<Reply, End> {
    let (x, y) = (x.cast_signed(), y.cast_signed());
    if ctx.dll().desktop.cursor == (Point { x, y }) {
        // 下にこのアプリのウィンドウが無ければ、WM_MOUSEMOVE を作るかに関わらず何も届かない。
        if ctx.dll().window_at(Point { x, y }).is_none() {
            return Ok(Reply::Return(TRUE));
        }
        return Err(unsupported("SetCursorPos", User32Case::SetCursorPosSameSpot));
    }
    let (user, core, env) = ctx.parts();
    input::move_cursor(user, core.process, env, x, y)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: カーソルの位置を POINT に書いて TRUE。書けなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn get_cursor_pos(ctx: &mut Ctx<'_, '_, User>, (point,): (u32,)) -> Result<Reply, End> {
    let cursor = ctx.dll().desktop.cursor;
    crate::win::user32::frame::write_point(ctx, point, [cursor.x, cursor.y])
}

/// # 契約
/// - 拒む: 256 以上の仮想キーなら `End`
/// - 後: 呼んだスレッドの待ち行列が見たキーの状態 (押した印と切り替えの印)。待ち行列が無ければ 0
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn get_key_state(ctx: &mut Ctx<'_, '_, User>, (vk,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    let vk = u8::try_from(vk).map_err(|_| unsupported("GetKeyState", User32Case::VirtualKeyAbove255))?;
    let value = ctx.dll().queues.get(&at.thread).map_or(0, |queue| queue.keys.key_state(Vk(vk)));
    Ok(Reply::Return(value))
}

/// # 契約
/// - 拒む: 256 以上の仮想キーなら `End`
/// - 後: 今のキーの状態と、前に尋ねてから押されたかの印。その印は消す
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn get_async_key_state(ctx: &mut Ctx<'_, '_, User>, (vk,): (u32,)) -> Result<Reply, End> {
    let vk = u8::try_from(vk).map_err(|_| unsupported("GetAsyncKeyState", User32Case::VirtualKeyAbove255))?;
    Ok(Reply::Return(ctx.dll_mut().desktop.keys.async_state(Vk(vk))))
}

/// KEYBDINPUT (INPUT の 4 バイト目から)。
struct KeybdInput {
    vk: u16,
    scan: u16,
    flags: u32,
    time: u32,
}

/// MOUSEINPUT (INPUT の 4 バイト目から)。dx・dy は MOUSEEVENTF_MOVE の無いときには使わない。
struct MouseInput {
    data: u32,
    flags: u32,
    time: u32,
}

/// INPUT の種類と中身。
enum RawInput {
    Keyboard(KeybdInput),
    Mouse(MouseInput),
    Other,
}

/// INPUT の 7 語 (type と、28 バイトの共用体の大きい方 MOUSEINPUT の 6 語) を名前のある欄へ分ける。
/// KEYBDINPUT は wVk・wScan・dwFlags・time・dwExtraInfo、MOUSEINPUT は dx・dy・mouseData・
/// dwFlags・time・dwExtraInfo。
///
/// # 契約
/// - 後: type で分けた KEYBDINPUT・MOUSEINPUT の欄。他の種類は `Other`
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn([u32; 7]) -> RawInput)]
const fn raw_input(words: [u32; 7]) -> RawInput {
    let [kind, first, second, third, fourth, fifth, _sixth] = words;
    match kind {
        INPUT_KEYBOARD => {
            let [vk0, vk1, scan0, scan1] = first.to_le_bytes();
            RawInput::Keyboard(KeybdInput { vk: u16::from_le_bytes([vk0, vk1]), scan: u16::from_le_bytes([scan0, scan1]), flags: second, time: third })
        }
        INPUT_MOUSE => RawInput::Mouse(MouseInput { data: third, flags: fourth, time: fifth }),
        _ => RawInput::Other,
    }
}

/// INPUT 一つを出来事にする。
///
/// # 契約
/// - 拒む: 時刻の指定、KEYEVENTF_SCANCODE と知らない旗、仮想キーか拡張キーを伴う KEYEVENTF_UNICODE、256 以上の仮想キー、8 ビットを超える走査コード、ボタンかホイールの一つ以外の MOUSEEVENTF、16 ビットを超えるホイールの量、INPUT_HARDWARE と知らない種類なら `End`
/// - 後: INPUT 一つの出来事 (キー、文字、ボタン、ホイール)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn([u32; 7]) -> Result<InputEvent, End>)]
fn input_event(words: [u32; 7]) -> Result<InputEvent, End> {
    const API: &str = "SendInput";
    match raw_input(words) {
        RawInput::Keyboard(KeybdInput { vk, scan, flags, time }) => {
            if time != 0 {
                return Err(unsupported(API, User32Case::TimedInput));
            }
            if flags & !(KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP | KEYEVENTF_UNICODE) != 0 {
                return Err(unsupported(API, User32Case::OtherKeyEventFlags));
            }
            let down = flags & KEYEVENTF_KEYUP == 0;
            if flags & KEYEVENTF_UNICODE != 0 {
                if vk != 0 || flags & KEYEVENTF_EXTENDEDKEY != 0 {
                    return Err(unsupported(API, User32Case::UnicodeWithVirtualKey));
                }
                return Ok(InputEvent::Text { unit: scan, down });
            }
            let vk = u8::try_from(vk).map_err(|_| unsupported(API, User32Case::VirtualKeyAbove255))?;
            let code = u8::try_from(scan).map_err(|_| unsupported(API, User32Case::ScanCodeOver8Bits))?;
            Ok(InputEvent::Key { vk: Vk(vk), scan: Scan { code, extended: flags & KEYEVENTF_EXTENDEDKEY != 0 }, down })
        }
        RawInput::Mouse(MouseInput { data, flags, time }) => {
            if time != 0 {
                return Err(unsupported(API, User32Case::TimedInput));
            }
            let mut found = MOUSE_FLAGS.iter().filter(|(flag, _)| flags & flag != 0);
            let known = MOUSE_FLAGS.iter().fold(0, |all, (flag, _)| all | flag);
            match (found.next(), found.next(), flags & !known) {
                (Some((_, Some((button, down)))), None, 0) => Ok(InputEvent::Button { button: *button, down: *down }),
                (Some((_, None)), None, 0) => Ok(InputEvent::Wheel { delta: i16::try_from(data.cast_signed()).map_err(|_| unsupported(API, User32Case::WheelOver16Bits))? }),
                (_, _, _) => Err(unsupported(API, User32Case::OtherMouseEvent)),
            }
        }
        RawInput::Other => Err(unsupported(API, User32Case::OtherInputType)),
    }
}

/// # 契約
/// - 拒む: 大きさが INPUT でないか 0 個なら ERROR_INVALID_PARAMETER で 0。1024 個を超えるか、`input_event` の拒むものなら `End`。読めなければ access violation
/// - 後: 全ての INPUT を出来事にしてから、順に注入して個数を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — INPUT を読むために借りる。注入の途中で止まれば、それまでの出来事が残る
/// - 順序: 全ての INPUT を読んで確かめ終えてから注入する
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn send_input(ctx: &mut Ctx<'_, '_, User>, (count, inputs, size): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "SendInput";
    if size != INPUT_LEN || count == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    if count > INPUT_LIMIT {
        return Err(unsupported(API, User32Case::InputsOver1024));
    }
    let mut events = Vec::new();
    for index in 0..count {
        let addr = inputs.wrapping_add(index.wrapping_mul(INPUT_LEN));
        let words = match ctx.read_or_raise::<[u32; 7]>(Va::new(addr))? {
            Ok(words) => words,
            Err(reply) => return Ok(reply),
        };
        events.push(input_event(words)?);
    }
    for event in events {
        let (user, core, env) = ctx.parts();
        input::inject_event(user, core.process, env, event)?;
    }
    Ok(Reply::Return(count))
}

/// # 契約
/// - 拒む: WM_SYSKEYDOWN・WM_SYSKEYUP、256 以上の仮想キー、ASCII 以外の文字なら `End`。MSG を読めなければ access violation
/// - 後: WM_KEYUP なら TRUE、WM_KEYDOWN 以外なら FALSE。WM_KEYDOWN なら US 配列の文字 (VK_PACKET なら送られた文字) の WM_CHAR を積んで TRUE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — MSG を読むために借り、呼んだスレッドの待ち行列を作った後で拒む
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn translate_message(ctx: &mut Ctx<'_, '_, User>, (msg,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "TranslateMessage";
    let Message { hwnd, message, wparam, lparam, time, pt } = match read_msg(ctx, msg)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    match message {
        WM_KEYUP => return Ok(Reply::Return(TRUE)),
        WM_SYSKEYDOWN | WM_SYSKEYUP => return Err(unsupported(API, User32Case::SysKeyMessage)),
        WM_KEYDOWN => {}
        _ => return Ok(Reply::Return(FALSE)),
    }
    crate::win::user32::msg::ensure_queue_in(ctx, at.thread)?;
    let queue = crate::win::user32::msg::queue(ctx.dll_mut(), at.thread)?;
    let unit = if wparam == u32::from(VK_PACKET.0) {
        Some(queue.packet)
    } else {
        let vk = u8::try_from(wparam).map_err(|_| unsupported(API, User32Case::VirtualKeyAbove255))?;
        us_char(Vk(vk), &queue.keys).map(u16::from)
    };
    if let Some(unit) = unit {
        if unit > 0x7F {
            return Err(unsupported(API, User32Case::NonAsciiCodePageChar));
        }
        let (user, core, env) = ctx.parts();
        post(user, core.process, env, at.thread, Message { hwnd, message: WM_CHAR, wparam: u32::from(unit), lparam, time, pt })?;
    }
    Ok(Reply::Return(TRUE))
}

/// カーソルの囲いを解く ClipCursor (NULL) の答え。
///
/// # 契約
/// - 拒む: 矩形があれば `None`
/// - 後: TRUE @kani(user_clip_release)
///
/// 篩型で絞らない: 番地はどの値でも (分けるだけ)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
const fn unclipped(rect: u32) -> Option<u32> {
    if rect == 0 { Some(TRUE) } else { None }
}

/// ClipCursor: カーソルの動ける範囲。範囲を狭める長方形は受けないので、いつも画面の全体。
///
/// # 契約
/// - 拒む: NULL でない長方形なら `Unsupported`
/// - 後: NULL は範囲を画面の全体にして TRUE。最後のエラーは変えない @test(sake::guests dxutwin::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn clip_cursor(_: &mut Ctx<'_, '_, User>, (rect,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(unclipped(rect).ok_or(unsupported("ClipCursor", User32Case::ClipCursorRect))?))
}
