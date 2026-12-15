//! 表示・活性化・フォーカス・カーソル・キーの状態・入力の関数。
//!
//! Windows 実機 (guest/input.golden) の順: 隠れたポップアップを見せると WM_SHOWWINDOW、
//! WM_WINDOWPOSCHANGING (SWP_SHOWWINDOW)、Z 順の WM_WINDOWPOSCHANGING、活性化 (WM_ACTIVATEAPP・
//! WM_NCACTIVATE・WM_ACTIVATE・フォーカス)、WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED を送り、
//! 0 を返す。見えるウィンドウへの SW_SHOW は何も送らず 0x18 を返す。

use super::api::{WM_MOVE, WM_SIZE};
use super::defproc::SIZE_RESTORED;
use super::input::{self, OTHER_APP_THREAD, WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, activation_steps, deactivation_steps, deliver, point_lparam};
use super::menu::{INIT_RESULT, WM_UAHINITMENU};
use super::keys::{VK_PACKET, us_char};
use super::msg::{post, read_msg};
use super::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use super::{Hwnd, Message, Point};
use crate::end::End;
use crate::host::{Button, InputEvent, Scan, Vk};
use crate::win::api::{At, FALSE, TRUE, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows, access_violation, state};

/// SW_HIDE・SW_SHOWNORMAL・SW_SHOW・SW_SHOWDEFAULT。
const SW_HIDE: u32 = 0;
const SW_SHOWNORMAL: u32 = 1;
const SW_SHOW: u32 = 5;
const SW_SHOWDEFAULT: u32 = 10;
/// 見えるウィンドウへの ShowWindow の結果 (Windows 実機)。
const WAS_VISIBLE: u32 = 0x18;
/// WM_SHOWWINDOW・WM_NCPAINT・WM_ERASEBKGND。
const WM_SHOWWINDOW: u32 = 0x0018;
const WM_NCPAINT: u32 = 0x0085;
const WM_ERASEBKGND: u32 = 0x0014;
/// 見せるときの SWP の組 (SWP_SHOWWINDOW・SWP_NOSIZE・SWP_NOMOVE)。
const SWP_SHOW: u32 = 0x0043;
/// 見せ終えたときの WM_WINDOWPOSCHANGED の組 (Windows 実機)。
const SWP_SHOWN: u32 = 0x1000_1843;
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
/// - 前: なし
/// - 拒む: 無いウィンドウなら `End` の形で失敗の答え
/// - 後: 見えるか隠れたそのウィンドウ (実機は別のスレッドの窓への操作も許す — membad プローブの xthread 系列)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn own_window<'w>(win: &'w Windows, env: &mut Env<'_>, at: At, api: &'static str, hwnd: u32) -> Result<Result<&'w super::Window, Reply>, End> {
    let _ = api;
    // 実機は無いウィンドウを ERROR_INVALID_WINDOW_HANDLE で 0 とする (membad プローブの showwin.brush/wild)。
    let window = match super::api::window_or_fail(win, env, at, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(Err(reply)),
    };
    Ok(Ok(window))
}

/// 活性のウィンドウが別のスレッドのものなら、それを非活性にする (そのスレッドへ積む)。前に活性
/// だったスレッドの番号 (無ければ他のアプリ)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 同じスレッドの別のウィンドウからの活性化なら `End`。スレッドかウィンドウの状態が無ければ内部の不変条件の違反
/// - 後: 活性のウィンドウが無ければ他のアプリの番号。あれば活性を外し、そのウィンドウへ非活性化の列を積んで、前に活性だったスレッドの番号を返す
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 活性を外した後で列を積む途中で止まる
/// - 順序: 活性を外してから非活性化の列を積む
pub(super) fn take_activation(win: &mut Windows, env: &mut Env<'_>, at: At, api: &'static str, hwnd: Hwnd) -> Result<u32, End> {
    let own = win.threads.get(&at.thread).map(|entry| entry.id).ok_or(state("スレッドの状態が無い"))?;
    let Some(active) = win.user.desktop.active else { return Ok(OTHER_APP_THREAD) };
    let thread = win.user.window(active.0).ok_or(state("活性のウィンドウが無い"))?.thread;
    if thread == at.thread && active != hwnd {
        return Err(unsupported(api, "同じスレッドの別のウィンドウからの活性化"));
    }
    let previous = win.threads.get(&thread).map(|entry| entry.id).ok_or(state("スレッドの状態が無い"))?;
    win.user.desktop.active = None;
    win.user.desktop.behind = false;
    deliver(win, env, active, deactivation_steps(active, own))?;
    Ok(previous)
}

/// # 契約
/// - 前: なし
/// - 拒む: 呼んだスレッドのウィンドウでない、[`show_framed`] の拒む枠つきのウィンドウ、見えるウィンドウへの SW_SHOWNORMAL、SW_SHOW・SW_SHOWNORMAL 以外、他のアプリが前面のときなら `End`
/// - 後: 隠れたウィンドウへの SW_HIDE は何も送らず FALSE。隠れた枠つきのウィンドウは [`show_framed`]。見えるウィンドウへの SW_SHOW なら前から見えていたと返す。隠れていれば前の活性を外し、WM_SHOWWINDOW から WM_WINDOWPOSCHANGED までの Windows と同じ順の列を始める
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 前の活性を外した後で列を始める途中で止まる
/// - 順序: 前の活性を外してから、見せる・活性にする・描く列を Windows と同じ順で送る
pub(super) fn show_window(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, command]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "ShowWindow";
    let window = match own_window(win, env, at, API, hwnd)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    // 隠れたウィンドウを隠しても何も送らず、前は隠れていたと返す (SDL 1.2 は作った直後に隠す)。
    if !window.visible && command == SW_HIDE {
        return Ok(Reply::Return(FALSE));
    }
    if window.window != window.client {
        return show_framed(win, env, at, Hwnd(hwnd), command);
    }
    let (visible, rect) = (window.visible, window.window);
    match (visible, command) {
        (true, SW_SHOW) => return Ok(Reply::Return(WAS_VISIBLE)),
        (false, SW_SHOW | SW_SHOWNORMAL) => {}
        (true, SW_SHOWNORMAL) => return Err(unsupported(API, "見えるウィンドウへの SW_SHOWNORMAL")),
        (_, _) => return Err(unsupported(API, "SW_SHOW・SW_SHOWNORMAL 以外の表示の指定")),
    }
    if !win.user.desktop.focused {
        return Err(unsupported(API, "他のアプリが前面のときにウィンドウを見せる"));
    }
    let handle = Hwnd(hwnd);
    let previous = take_activation(win, env, at, API, handle)?;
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
    seq::run(win, env, at.thread, steps, Done::Value(0))
}

/// 枠とメニューの行のある隠れた重なるウィンドウを SW_SHOWDEFAULT で見せる (NScripter の WinMain)。Windows 実機
/// (guest/showframed.golden、他のアプリが前面) の順: WM_SHOWWINDOW、(最後のエラーを 0 に)、WM_WINDOWPOSCHANGING
/// (SWP_SHOWWINDOW)、Z 順の WM_WINDOWPOSCHANGING、前面にしない活性化 (WM_ACTIVATEAPP・WM_NCACTIVATE (0)・WM_ACTIVATE・
/// フォーカス)、WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED、WM_UAHINITMENU、まだ送っていない WM_SIZE と WM_MOVE。
/// Z 順の後ろの窓はどれも他のアプリのウィンドウ。見せた後で DWM の WM_DWMNCRENDERINGCHANGED (1) が投函される。
/// ウィンドウは前面のアプリのウィンドウの後ろに出るので、カーソルの下のウィンドウは変わらず、マウスのメッセージは
/// 作らない (Windows 実機: 画面の中央のカーソルがウィンドウの長方形の内でも WM_SETCURSOR・WM_MOUSEMOVE が来ない)。
///
/// # 契約
/// - 前: `hwnd` は呼んだスレッドの枠つきのウィンドウ @caller
/// - 拒む: SW_SHOWDEFAULT の他、見えるウィンドウ、メニューの行の無いウィンドウ、WM_SIZE と WM_MOVE を送った後のウィンドウ、他のアプリが前面でないか活性のウィンドウがあるとき、kome の失敗なら `End`
/// - 後: WM_DWMNCRENDERINGCHANGED を投函し、上の順の列を始めて 0 (前は隠れていた) を返す @test(sake::showframed showframed::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 投函するか WM_SIZE と WM_MOVE を送ったことにした後で列を始める途中で止まる
fn show_framed(win: &mut Windows, env: &mut Env<'_>, at: At, handle: Hwnd, command: u32) -> Result<Reply, End> {
    const API: &str = "ShowWindow";
    if command != SW_SHOWDEFAULT {
        return Err(unsupported(API, "枠つきのウィンドウへの SW_SHOWDEFAULT の他の表示の指定"));
    }
    let window = win.user.window(handle.0).ok_or(state("見せるウィンドウが無い"))?;
    if window.visible {
        return Err(unsupported(API, "見える枠つきのウィンドウを見せる"));
    }
    if window.menu.is_none() {
        return Err(unsupported(API, "メニューの行の無い枠つきのウィンドウを見せる"));
    }
    if !window.size_pending {
        return Err(unsupported(API, "WM_SIZE と WM_MOVE を送った後の枠つきのウィンドウを見せる"));
    }
    if !win.user.desktop.focused || win.user.desktop.active.is_some() {
        return Err(unsupported(API, "他のアプリが前面でないか活性のウィンドウがあるときに枠つきのウィンドウを見せる"));
    }
    let client = window.client;
    let (width, height) = client.size();
    let time = super::millis(env.kernel.now());
    let pt = win.user.desktop.cursor;
    post(win, env, at.thread, Message { hwnd: handle.0, message: super::defproc::WM_DWMNCRENDERINGCHANGED, wparam: 1, lparam: 0, time, pt })?;
    if let Some(window) = win.user.windows.get_mut(&handle) {
        window.size_pending = false;
    }
    let pos = |flags| Param::Pos(WindowPos { hwnd: handle, after: OTHER_APP_WINDOW, rect: [0; 4], flags });
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd: handle, message, wparam, lparam, check });
    let steps = vec![
        send(WM_SHOWWINDOW, Param::Value(1), Param::Value(0), Check::Nothing),
        Step::Succeed,
        send(WM_WINDOWPOSCHANGING, Param::Value(0), pos(SWP_SHOW), Check::Nothing),
        Step::Effect(Effect::Show(handle)),
        send(WM_WINDOWPOSCHANGING, Param::Value(0), pos(input::SWP_ZORDER), Check::Nothing),
        Step::Effect(Effect::ActivateBehind(handle)),
        send(WM_ACTIVATEAPP, Param::Value(1), Param::Value(OTHER_APP_THREAD), Check::Nothing),
        send(WM_NCACTIVATE, Param::Value(0), Param::Value(0), Check::Nothing),
        send(WM_ACTIVATE, Param::Value(1), Param::Value(0), Check::Nothing),
        Step::FocusIfNone(handle),
        send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing),
        send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
        send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: SWP_SHOWN }, Check::Nothing),
        send(WM_UAHINITMENU, Param::Value(0), Param::MenuInit(handle), Check::Equals(INIT_RESULT)),
        Step::Send(Send::values(handle, WM_SIZE, SIZE_RESTORED, (height & 0xFFFF) << 16 | (width & 0xFFFF))),
        Step::Send(Send::values(handle, WM_MOVE, 0, point_lparam(Point { x: client.left, y: client.top }))),
    ];
    seq::run(win, env, at.thread, steps, Done::Value(0))
}

/// # 契約
/// - 前: なし
/// - 拒む: 呼んだスレッドのウィンドウでない、隠れたウィンドウ、他のアプリが前面のとき、活性のウィンドウが無いときなら `End`
/// - 後: もう活性なら TRUE。他は前の活性を外し、活性化の列を始めて TRUE を返す
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 前の活性を外した後で列を作る途中で止まる
/// - 順序: 前の活性を外してから活性化の列を送る
pub(super) fn set_foreground_window(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "SetForegroundWindow";
    let window = match own_window(win, env, at, API, hwnd)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    if !window.visible {
        return Err(unsupported(API, "隠れたウィンドウ"));
    }
    if !win.user.desktop.focused {
        return Err(unsupported(API, "他のアプリが前面のとき"));
    }
    let handle = Hwnd(hwnd);
    match win.user.desktop.active {
        Some(active) if active == handle && win.user.desktop.behind => {
            return seq::run(win, env, at.thread, foreground_steps(handle), Done::Value(TRUE));
        }
        Some(active) if active == handle => return Ok(Reply::Return(TRUE)),
        Some(_) => {}
        None => return Err(unsupported(API, "活性のウィンドウが無いとき")),
    }
    let previous = take_activation(win, env, at, API, handle)?;
    let steps = activation_steps(win, handle, previous)?;
    seq::run(win, env, at.thread, steps, Done::Value(TRUE))
}

/// 前面でない活性のウィンドウ `hwnd` を前面にする段 (Windows 実機 guest/sdlwindow.golden:
/// WM_NCACTIVATE (1)、Z 順の WM_WINDOWPOSCHANGING、WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED)。
///
/// # 契約
/// - 前: なし
/// - 後: 前面にする効果と、Windows と同じ順に送る段 @test(the_sdlwindow_scenario_translated_matches_windows)
fn foreground_steps(hwnd: Hwnd) -> Vec<Step> {
    let send = |message, wparam, lparam| Step::Send(Send { hwnd, message, wparam, lparam, check: Check::Nothing });
    vec![
        Step::Effect(Effect::Foreground),
        send(WM_NCACTIVATE, Param::Value(1), Param::Value(0)),
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd, after: OTHER_APP_WINDOW, rect: [0; 4], flags: input::SWP_ZORDER })),
        send(WM_NCPAINT, Param::Value(1), Param::Value(0)),
        Step::Send(Send { hwnd, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(hwnd) }),
        send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd, after: OTHER_APP_WINDOW, flags: input::SWP_ZORDER_CHANGED }),
        Step::Effect(Effect::Arranged),
    ]
}

/// 他のアプリのウィンドウのハンドル (前面でない活性のウィンドウがあるときの前面のウィンドウと、
/// Z 順でその前にあるウィンドウ。sake のウィンドウの番号は偶数なので、奇数のこの値と重ならない)。
pub(super) const OTHER_APP_WINDOW: u32 = 0x0001_0001;

/// # 契約
/// - 前: なし
/// - 拒む: ホストのウィンドウがフォーカスを持たないなら `End`
/// - 後: 活性のウィンドウ。それが無いか前面でなければ他のアプリのウィンドウ
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn get_foreground_window(win: &mut Windows, _: &mut Env<'_>, _: At, []: [u32; 0]) -> Result<Reply, End> {
    match (win.user.desktop.focused, win.user.desktop.active) {
        (true, Some(_)) if win.user.desktop.behind => Ok(Reply::Return(OTHER_APP_WINDOW)),
        (true, Some(active)) => Ok(Reply::Return(active.0)),
        // まだ活性のウィンドウが無い: 前面は他のアプリのウィンドウ (Windows 実機 guest/sdlwindow.golden)。
        (true, None) => Ok(Reply::Return(OTHER_APP_WINDOW)),
        (false, _) => Err(unsupported("GetForegroundWindow", "他のアプリのウィンドウが前面のとき")),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: NULL、呼んだスレッドのウィンドウでない、別のウィンドウからのフォーカスの移動、活性でないウィンドウなら `End`
/// - 後: もうフォーカスがあればそのハンドル。フォーカスが無く活性なら、フォーカスを移す列を始める
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 呼んだスレッドの待ち行列を作った後で拒む
pub(super) fn set_focus(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "SetFocus";
    if hwnd == 0 {
        return Err(unsupported(API, "NULL (フォーカスを外す)"));
    }
    if let Err(reply) = own_window(win, env, at, API, hwnd)? {
        return Ok(reply);
    }
    let handle = Hwnd(hwnd);
    super::msg::ensure_queue(win, env, at.thread)?;
    let current = super::msg::queue(win, at.thread)?.focus;
    match current {
        Some(focus) if focus == handle => Ok(Reply::Return(hwnd)),
        Some(_) => Err(unsupported(API, "別のウィンドウからのフォーカスの移動")),
        None if win.user.desktop.active == Some(handle) => seq::run(win, env, at.thread, vec![Step::Focus(handle)], Done::Value(0)),
        None => Err(unsupported(API, "活性でないウィンドウ")),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 呼んだスレッドのフォーカスのウィンドウ。無ければ 0
/// - 変える: なし
pub(super) fn get_focus(win: &mut Windows, _: &mut Env<'_>, at: At, []: [u32; 0]) -> Result<Reply, End> {
    let focus = win.user.queues.get(&at.thread).and_then(|queue| queue.focus);
    Ok(Reply::Return(focus.map_or(0, |hwnd| hwnd.0)))
}

/// # 契約
/// - 前: なし
/// - 拒む: アプリのウィンドウの上で位置の変わらない呼び出しなら `End`
/// - 後: 位置が同じで下にウィンドウが無ければ何もしない。他はカーソルを動かして WM_MOUSEMOVE を積み、TRUE を返す
/// - 変える: env, win
/// - 失敗: 変えうる env, win — カーソルを動かす途中で止まる
pub(super) fn set_cursor_pos(win: &mut Windows, env: &mut Env<'_>, _: At, [x, y]: [u32; 2]) -> Result<Reply, End> {
    let (x, y) = (x.cast_signed(), y.cast_signed());
    if win.user.desktop.cursor == (Point { x, y }) {
        // 下にこのアプリのウィンドウが無ければ、WM_MOUSEMOVE を作るかに関わらず何も届かない。
        if win.window_at(Point { x, y }).is_none() {
            return Ok(Reply::Return(TRUE));
        }
        return Err(unsupported("SetCursorPos", "ウィンドウの上で位置の変わらない SetCursorPos"));
    }
    input::move_cursor(win, env, x, y)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: カーソルの位置を POINT に書いて TRUE。書けなければ access violation
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_cursor_pos(win: &mut Windows, env: &mut Env<'_>, at: At, [point]: [u32; 1]) -> Result<Reply, End> {
    let cursor = win.user.desktop.cursor;
    super::frame::write_point(win, env, at, point, [cursor.x, cursor.y])
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 範囲の外の仮想キーは ERROR_INVALID_PARAMETER で 0。他は呼んだスレッドの待ち行列が見たキーの状態 (押した印と切り替えの印)。待ち行列が無ければ 0
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
pub(super) fn get_key_state(win: &mut Windows, env: &mut Env<'_>, at: At, [vk]: [u32; 1]) -> Result<Reply, End> {
    // 実機は範囲外の仮想キーに ERROR_INVALID_PARAMETER で 0 を返す (membad プローブの vk.256/vk.1000/vk.neg1)。
    let value = match u8::try_from(vk) {
        Ok(vk) => win.user.queues.get(&at.thread).map_or(0, |queue| queue.keys.key_state(Vk(vk))),
        Err(_) => return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0),
    };
    Ok(Reply::Return(value))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 今のキーの状態と、前に尋ねてから押されたかの印。その印は消す
/// - 変える: win.user
/// - 失敗: 何も変えない
pub(super) fn get_async_key_state(win: &mut Windows, _: &mut Env<'_>, _: At, [vk]: [u32; 1]) -> Result<Reply, End> {
    // 実機は範囲外の仮想キーに 0 を返す (membad プローブの vk 系列)。
    match u8::try_from(vk) {
        Ok(vk) => Ok(Reply::Return(win.user.desktop.keys.async_state(Vk(vk)))),
        Err(_) => Ok(Reply::Return(0)),
    }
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
/// - 前: なし
/// - 後: type で分けた KEYBDINPUT・MOUSEINPUT の欄。他の種類は `Other`
fn raw_input(words: [u32; 7]) -> RawInput {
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
/// - 前: なし
/// - 拒む: 時刻の指定、KEYEVENTF_SCANCODE と知らない旗、仮想キーか拡張キーを伴う KEYEVENTF_UNICODE、256 以上の仮想キー、8 ビットを超える走査コード、ボタンかホイールの一つ以外の MOUSEEVENTF、16 ビットを超えるホイールの量、INPUT_HARDWARE と知らない種類なら `End`
/// - 後: INPUT 一つの出来事 (キー、文字、ボタン、ホイール)
/// - 失敗: 何も変えない
fn input_event(words: [u32; 7]) -> Result<InputEvent, End> {
    const API: &str = "SendInput";
    match raw_input(words) {
        RawInput::Keyboard(KeybdInput { vk, scan, flags, time }) => {
            if time != 0 {
                return Err(unsupported(API, "時刻を指定した INPUT"));
            }
            if flags & !(KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP | KEYEVENTF_UNICODE) != 0 {
                return Err(unsupported(API, "KEYEVENTF_SCANCODE と知らない KEYEVENTF の組"));
            }
            let down = flags & KEYEVENTF_KEYUP == 0;
            if flags & KEYEVENTF_UNICODE != 0 {
                if vk != 0 || flags & KEYEVENTF_EXTENDEDKEY != 0 {
                    return Err(unsupported(API, "仮想キーか拡張キーを伴う KEYEVENTF_UNICODE"));
                }
                return Ok(InputEvent::Text { unit: scan, down });
            }
            let vk = u8::try_from(vk).map_err(|_| unsupported(API, "256 以上の仮想キー"))?;
            let code = u8::try_from(scan).map_err(|_| unsupported(API, "8 ビットを超える走査コード"))?;
            Ok(InputEvent::Key { vk: Vk(vk), scan: Scan { code, extended: flags & KEYEVENTF_EXTENDEDKEY != 0 }, down })
        }
        RawInput::Mouse(MouseInput { data, flags, time }) => {
            if time != 0 {
                return Err(unsupported(API, "時刻を指定した INPUT"));
            }
            let mut found = MOUSE_FLAGS.iter().filter(|(flag, _)| flags & flag != 0);
            let known = MOUSE_FLAGS.iter().fold(0, |all, (flag, _)| all | flag);
            match (found.next(), found.next(), flags & !known) {
                (Some((_, Some((button, down)))), None, 0) => Ok(InputEvent::Button { button: *button, down: *down }),
                (Some((_, None)), None, 0) => Ok(InputEvent::Wheel { delta: i16::try_from(data.cast_signed()).map_err(|_| unsupported(API, "16 ビットを超えるホイールの量"))? }),
                (_, _, _) => Err(unsupported(API, "ボタンかホイールの一つ以外の MOUSEEVENTF (移動・XBUTTON・横のホイール・組)")),
            }
        }
        RawInput::Other => Err(unsupported(API, "INPUT_HARDWARE と知らない種類の INPUT")),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: 大きさが INPUT でないか 0 個なら ERROR_INVALID_PARAMETER で 0。1024 個を超えるか、`input_event` の拒むものなら `End`。読めなければ access violation
/// - 後: 全ての INPUT を出来事にしてから、順に注入して個数を返す
/// - 変える: env, win
/// - 失敗: 変えうる env, win — INPUT を読むために借りる。注入の途中で止まれば、それまでの出来事が残る
/// - 順序: 全ての INPUT を読んで確かめ終えてから注入する
pub(super) fn send_input(win: &mut Windows, env: &mut Env<'_>, at: At, [count, inputs, size]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "SendInput";
    if size != INPUT_LEN || count == 0 {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    if count > INPUT_LIMIT {
        return Err(unsupported(API, "1024 個を超える INPUT"));
    }
    let mut events = Vec::new();
    for index in 0..count {
        let addr = inputs.wrapping_add(index.wrapping_mul(INPUT_LEN));
        let words = match super::api::words::<7>(win, env, addr)? {
            Ok(words) => words,
            Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
        };
        events.push(input_event(words)?);
    }
    for event in events {
        input::inject(win, env, event)?;
    }
    Ok(Reply::Return(count))
}

/// # 契約
/// - 前: なし
/// - 拒む: WM_SYSKEYDOWN・WM_SYSKEYUP、256 以上の仮想キー、ASCII 以外の文字なら `End`。MSG を読めなければ access violation
/// - 後: WM_KEYUP なら TRUE、WM_KEYDOWN 以外なら FALSE。WM_KEYDOWN なら US 配列の文字 (VK_PACKET なら送られた文字) の WM_CHAR を積んで TRUE
/// - 変える: env, win
/// - 失敗: 変えうる env, win — MSG を読むために借り、呼んだスレッドの待ち行列を作った後で拒む
pub(super) fn translate_message(win: &mut Windows, env: &mut Env<'_>, at: At, [msg]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "TranslateMessage";
    let Message { hwnd, message, wparam, lparam, time, pt } = match read_msg(win, env, at, msg)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    match message {
        WM_KEYUP => return Ok(Reply::Return(TRUE)),
        WM_SYSKEYDOWN | WM_SYSKEYUP => return Err(unsupported(API, "WM_SYSKEYDOWN・WM_SYSKEYUP")),
        WM_KEYDOWN => {}
        _ => return Ok(Reply::Return(FALSE)),
    }
    super::msg::ensure_queue(win, env, at.thread)?;
    let queue = super::msg::queue(win, at.thread)?;
    let unit = if wparam == u32::from(VK_PACKET.0) {
        Some(queue.packet)
    } else {
        // 256 以上の仮想キーは物理的にありえない — 文字にならないキーと同じく何も投稿しない (toascii.vk* の測定と同じ規則)。
        match u8::try_from(wparam) {
            Ok(vk) => us_char(Vk(vk), &queue.keys).map(u16::from),
            Err(_) => None,
        }
    };
    if let Some(unit) = unit {
        if unit > 0x7F {
            return Err(unsupported(API, "ASCII 以外の文字 (コードページの変換)"));
        }
        post(win, env, at.thread, Message { hwnd, message: WM_CHAR, wparam: u32::from(unit), lparam, time, pt })?;
    }
    Ok(Reply::Return(TRUE))
}
