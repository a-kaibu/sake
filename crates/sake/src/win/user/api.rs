//! user32 の関数の表と、クラス・ウィンドウの関数。メッセージとタイマの関数は [`super::msg`]。

use super::defproc::def_window_proc_a;
use super::input_api::{get_async_key_state, get_cursor_pos, get_focus, get_foreground_window, get_key_state, send_input, set_cursor_pos, set_focus, set_foreground_window, show_window, translate_message};
use super::paint::{begin_paint, end_paint, get_dc, invalidate_rect, release_dc, update_window};
use super::msg::{dispatch_message_a, get_message_a, kill_timer, peek_message_a, post_message_a, post_quit_message, send_message_a, set_timer};
use super::{Class, Hwnd, Life, Rect, Window, class_key};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::gdi::fill_rect;
use crate::win::callback::{Arg, Callback, CreateStep, DestroyStep, Then};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows, access_violation, state};
use kome::ThreadId;
use sake_cpu::exec::MemFault;

/// 実装している user32 の関数。
pub static APIS: [Api; 34] = [
    api!("user32", "RegisterClassA", register_class_a, 1),
    api!("user32", "UnregisterClassA", unregister_class_a, 2),
    api!("user32", "CreateWindowExA", create_window_ex_a, 12),
    api!("user32", "DestroyWindow", destroy_window, 1),
    api!("user32", "IsWindow", is_window, 1),
    api!("user32", "DefWindowProcA", def_window_proc_a, 4),
    api!("user32", "GetWindowLongA", get_window_long_a, 2),
    api!("user32", "SetWindowLongA", set_window_long_a, 3),
    api!("user32", "SendMessageA", send_message_a, 4),
    api!("user32", "PostMessageA", post_message_a, 4),
    api!("user32", "PeekMessageA", peek_message_a, 5),
    api!("user32", "GetMessageA", get_message_a, 4),
    api!("user32", "DispatchMessageA", dispatch_message_a, 1),
    api!("user32", "PostQuitMessage", post_quit_message, 1),
    api!("user32", "SetTimer", set_timer, 4),
    api!("user32", "KillTimer", kill_timer, 2),
    api!("user32", "FillRect", fill_rect, 3),
    api!("user32", "ShowWindow", show_window, 2),
    api!("user32", "SetForegroundWindow", set_foreground_window, 1),
    api!("user32", "GetForegroundWindow", get_foreground_window, 0),
    api!("user32", "SetFocus", set_focus, 1),
    api!("user32", "GetFocus", get_focus, 0),
    api!("user32", "SetCursorPos", set_cursor_pos, 2),
    api!("user32", "GetCursorPos", get_cursor_pos, 1),
    api!("user32", "SendInput", send_input, 3),
    api!("user32", "GetKeyState", get_key_state, 1),
    api!("user32", "GetAsyncKeyState", get_async_key_state, 1),
    api!("user32", "TranslateMessage", translate_message, 1),
    api!("user32", "GetDC", get_dc, 1),
    api!("user32", "ReleaseDC", release_dc, 2),
    api!("user32", "BeginPaint", begin_paint, 2),
    api!("user32", "EndPaint", end_paint, 2),
    api!("user32", "InvalidateRect", invalidate_rect, 3),
    api!("user32", "UpdateWindow", update_window, 1),
];

/// WM_NULL。
pub const WM_NULL: u32 = 0x0000;
/// WM_CREATE。
pub const WM_CREATE: u32 = 0x0001;
/// WM_DESTROY。
pub const WM_DESTROY: u32 = 0x0002;
/// WM_MOVE。
pub const WM_MOVE: u32 = 0x0003;
/// WM_SIZE。
pub const WM_SIZE: u32 = 0x0005;
/// WM_CLOSE。
pub const WM_CLOSE: u32 = 0x0010;
/// WM_NCCREATE。
pub const WM_NCCREATE: u32 = 0x0081;
/// WM_NCDESTROY。
pub const WM_NCDESTROY: u32 = 0x0082;
/// WM_NCCALCSIZE。
pub const WM_NCCALCSIZE: u32 = 0x0083;
/// WM_UAHDESTROYWINDOW (文書に無い番号。Windows 実機は DestroyWindow の最初に送る)。
pub const WM_UAHDESTROYWINDOW: u32 = 0x0090;
/// WM_USER。
pub const WM_USER: u32 = 0x0400;

/// WS_POPUP。
const WS_POPUP: u32 = 0x8000_0000;
/// WS_VISIBLE。
pub const WS_VISIBLE: u32 = 0x1000_0000;
/// 描画だけに効く様式 (WS_CLIPSIBLINGS・WS_CLIPCHILDREN)。描画の無い今の範囲では作成に影響しない。
const WS_CLIP: u32 = 0x0400_0000 | 0x0200_0000;
/// CW_USEDEFAULT。
const CW_USEDEFAULT: u32 = 0x8000_0000;
/// CS_VREDRAW・CS_HREDRAW・CS_DBLCLKS・CS_OWNDC。
const CS_KNOWN: u32 = 0x0001 | 0x0002 | 0x0008 | super::paint::CS_OWNDC;
/// SIZE_RESTORED。
const SIZE_RESTORED: u32 = 0;
/// WNDCLASSA の大きさ。
const WNDCLASSA_LEN: usize = 40;
/// 名前の長さの上限 (クラスの名前と題名)。
const NAME_LIMIT: usize = 256;
/// ウィンドウごとの追加のバイト数の上限。
const EXTRA_LIMIT: u32 = 1024;
/// GWL_* の番号。
const GWL_WNDPROC: u32 = (-4i32).cast_unsigned();
const GWL_HINSTANCE: u32 = (-6i32).cast_unsigned();
const GWL_HWNDPARENT: u32 = (-8i32).cast_unsigned();
const GWL_ID: u32 = (-12i32).cast_unsigned();
const GWL_STYLE: u32 = (-16i32).cast_unsigned();
const GWL_EXSTYLE: u32 = (-20i32).cast_unsigned();
const GWL_USERDATA: u32 = (-21i32).cast_unsigned();
/// システムのウィンドウクラスの名前 (大文字)。
const SYSTEM_CLASSES: [&[u8]; 9] =
    [b"BUTTON", b"EDIT", b"STATIC", b"LISTBOX", b"COMBOBOX", b"SCROLLBAR", b"MDICLIENT", b"COMBOLBOX", b"#32770"];

/// `addr` からの `N` 個の u32。読めなければその失敗。
pub(super) fn words<const N: usize>(win: &Windows, env: &mut Env<'_>, addr: u32) -> Result<Result<[u32; N], MemFault>, End> {
    let mut out = [0u32; N];
    let read = env.mem(win.process, |mem| {
        let mut at = Va::new(addr);
        for word in &mut out {
            *word = mem.read_u32(at)?;
            at = at.wrapping_add(4);
        }
        Ok(())
    })?;
    Ok(read.map(|()| out))
}

/// ゲストの名前 (C の文字列)。HIWORD が 0 ならアトムとして `Err(atom)`。
pub(super) fn name(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, addr: u32) -> Result<Result<Result<Vec<u8>, u16>, Reply>, End> {
    if addr >> 16 == 0 {
        return Ok(Ok(Err(u16::try_from(addr).unwrap_or(0))));
    }
    match env.mem(win.process, |mem| mem.read_c_string(Va::new(addr), NAME_LIMIT))? {
        Ok(Some(text)) => Ok(Ok(Ok(text))),
        Ok(None) => Err(unsupported(api, "256 バイトを超える名前")),
        Err(fault) => Ok(Err(Reply::Raise(access_violation(at.eip, fault)))),
    }
}

/// `hwnd` のウィンドウ。無ければ ERROR_INVALID_WINDOW_HANDLE で `value` を返す。
pub(super) fn window_or_fail<'w>(win: &'w Windows, env: &mut Env<'_>, at: At, hwnd: u32, value: u32) -> Result<Result<&'w Window, Reply>, End> {
    match win.user.window(hwnd) {
        Some(window) => Ok(Ok(window)),
        None => Ok(Err(win.fail(env, at.thread, WinError::INVALID_WINDOW_HANDLE, value)?)),
    }
}

/// ウィンドウの手続きを呼ぶ。手続きは呼ぶ時点のもの (作成の途中で取り替えられていてもよい)。
pub(super) fn send(win: &Windows, hwnd: Hwnd, message: u32, wparam: Arg, lparam: Arg, then: Then) -> Result<Reply, End> {
    let window = win.user.window(hwnd.0).ok_or(state("送り先のウィンドウが無い"))?;
    Ok(Reply::Call(Callback { target: window.proc_addr, args: vec![Arg::Value(hwnd.0), Arg::Value(message), wparam, lparam], then }))
}

fn register_class_a(win: &mut Windows, env: &mut Env<'_>, at: At, [wc]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "RegisterClassA";
    let fields = match words::<{ WNDCLASSA_LEN / 4 }>(win, env, wc)? {
        Ok(fields) => fields,
        Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
    };
    let [style, proc_addr, class_extra, window_extra, instance, _icon, cursor, background, menu_name, class_name] = fields;
    if style & !CS_KNOWN != 0 {
        return Err(unsupported(API, "CS_VREDRAW・CS_HREDRAW・CS_DBLCLKS・CS_OWNDC 以外の様式"));
    }
    if class_extra != 0 {
        return Err(unsupported(API, "クラスの追加のバイト"));
    }
    if window_extra > EXTRA_LIMIT {
        return Err(unsupported(API, "1024 バイトを超えるウィンドウの追加のバイト"));
    }
    if menu_name != 0 {
        return Err(unsupported(API, "メニューの名前"));
    }
    let text = match name(win, env, at, API, class_name)? {
        Ok(Ok(text)) => text,
        Ok(Err(_)) => return Err(unsupported(API, "アトムで指定したクラスの名前")),
        Err(reply) => return Ok(reply),
    };
    let key = class_key(&text);
    if win.user.find_class(&key, instance).is_some() {
        return win.fail(env, at.thread, WinError::CLASS_ALREADY_EXISTS, 0);
    }
    let atom = win.user.take_atom().ok_or(End::Limit(kome::Resource::HostMemory))?;
    win.user.classes.insert(atom, Class { key, atom, instance, proc_addr, style, window_extra, background, cursor, windows: 0 });
    Ok(Reply::Return(u32::from(atom)))
}

fn unregister_class_a(win: &mut Windows, env: &mut Env<'_>, at: At, [class_name, instance]: [u32; 2]) -> Result<Reply, End> {
    let found = match name(win, env, at, "UnregisterClassA", class_name)? {
        Ok(Ok(text)) => win.user.find_class(&class_key(&text), instance),
        Ok(Err(atom)) => win.user.classes.get(&atom).filter(|class| class.instance == instance).map(|class| class.atom),
        Err(reply) => return Ok(reply),
    };
    let Some(atom) = found else { return win.fail(env, at.thread, WinError::CLASS_DOES_NOT_EXIST, FALSE) };
    if win.user.classes.get(&atom).is_some_and(|class| class.windows > 0) {
        return win.fail(env, at.thread, WinError::CLASS_HAS_WINDOWS, FALSE);
    }
    win.user.classes.remove(&atom);
    Ok(Reply::Return(TRUE))
}

/// CREATESTRUCTA の 48 バイト。
fn create_struct(args: &[u32; 12]) -> Vec<u8> {
    let [ex_style, class, name, style, x, y, cx, cy, parent, menu, instance, param] = *args;
    [param, instance, menu, parent, cy, cx, y, x, style, name, class, ex_style].iter().flat_map(|word| word.to_le_bytes()).collect()
}

fn create_window_ex_a(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 12]) -> Result<Reply, End> {
    const API: &str = "CreateWindowExA";
    let [ex_style, class_name, _title, style, x, y, cx, cy, parent, menu, instance, _param] = args;
    if style & !(WS_POPUP | WS_CLIP) != 0 || style & WS_POPUP == 0 {
        return Err(unsupported(API, "隠れたポップアップ以外の様式"));
    }
    if ex_style != 0 {
        return Err(unsupported(API, "拡張の様式"));
    }
    if parent != 0 || menu != 0 {
        return Err(unsupported(API, "親・持ち主・メニューの指定"));
    }
    if [x, y, cx, cy].contains(&CW_USEDEFAULT) {
        return Err(unsupported(API, "CW_USEDEFAULT の位置と大きさ"));
    }
    let atom = match name(win, env, at, API, class_name)? {
        Ok(Ok(text)) => {
            let key = class_key(&text);
            if SYSTEM_CLASSES.contains(&key.as_slice()) {
                return Err(unsupported(API, "システムのウィンドウクラス"));
            }
            win.user.find_class(&key, instance)
        }
        Ok(Err(atom)) => win.user.classes.get(&atom).map(|class| class.atom),
        Err(reply) => return Ok(reply),
    };
    let Some(class) = atom.and_then(|atom| win.user.classes.get_mut(&atom)) else {
        return win.fail(env, at.thread, WinError::CANNOT_FIND_WND_CLASS, 0);
    };
    class.windows = class.windows.saturating_add(1);
    let (atom, proc_addr, extra) = (class.atom, class.proc_addr, class.window_extra);
    let hwnd = win.user.take_hwnd().ok_or(End::Limit(kome::Resource::HostMemory))?;
    let signed = |value: u32| value.cast_signed();
    let rect = Rect {
        left: signed(x),
        top: signed(y),
        right: signed(x).saturating_add(signed(cx)),
        bottom: signed(y).saturating_add(signed(cy)),
    };
    let window = Window {
        atom,
        thread: at.thread,
        proc_addr,
        style,
        ex_style,
        instance,
        window: rect,
        client: rect,
        text: Vec::new(),
        user_data: 0,
        extra: vec![0; usize::try_from(extra).unwrap_or(0)],
        life: Life::Creating,
        visible: false,
        update: crate::win::gdi::surface::Region::default(),
        erase: false,
        unerased: false,
        surface: Vec::new(),
        drawn: false,
    };
    win.user.windows.insert(hwnd, window);
    win.user.creating.insert(hwnd, args);
    send(win, hwnd, WM_NCCREATE, Arg::Value(0), Arg::Block(create_struct(&args)), Then::Create { hwnd, step: CreateStep::NcCreate })
}

/// CreateWindowExA の続き: 戻ってきたメッセージ `step` の結果 `result` を受け、次を送る。
fn create_step(win: &mut Windows, hwnd: Hwnd, step: CreateStep, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    const API: &str = "CreateWindowExA";
    let args = *win.user.creating.get(&hwnd).ok_or(state("作成の途中のウィンドウの引数が無い"))?;
    let window = win.user.windows.get_mut(&hwnd).ok_or(state("作成の途中のウィンドウが無い"))?;
    let next = |step| Then::Create { hwnd, step };
    match step {
        CreateStep::NcCreate => {
            if result == 0 {
                return Err(unsupported(API, "WM_NCCREATE か WM_CREATE が作成を拒む"));
            }
            let rect = window.window.bytes().to_vec();
            send(win, hwnd, WM_NCCALCSIZE, Arg::Value(0), Arg::Block(rect), next(CreateStep::NcCalcSize))
        }
        CreateStep::NcCalcSize => {
            let bytes: [u8; 16] = contents.first().and_then(|bytes| bytes.as_slice().try_into().ok()).ok_or(state("WM_NCCALCSIZE の長方形"))?;
            window.client = Rect::from_bytes(bytes);
            send(win, hwnd, WM_CREATE, Arg::Value(0), Arg::Block(create_struct(&args)), next(CreateStep::Create))
        }
        CreateStep::Create => {
            if result == u32::MAX {
                return Err(unsupported(API, "WM_NCCREATE か WM_CREATE が作成を拒む"));
            }
            let (width, height) = window.client.size();
            let size = (height & 0xFFFF) << 16 | (width & 0xFFFF);
            send(win, hwnd, WM_SIZE, Arg::Value(SIZE_RESTORED), Arg::Value(size), next(CreateStep::Size))
        }
        CreateStep::Size => {
            let low = |value: i32| value.cast_unsigned() & 0xFFFF;
            let origin = low(window.client.top) << 16 | low(window.client.left);
            send(win, hwnd, WM_MOVE, Arg::Value(0), Arg::Value(origin), next(CreateStep::Move))
        }
        CreateStep::Move => {
            window.life = Life::Alive;
            win.user.creating.remove(&hwnd);
            Ok(Reply::Return(hwnd.0))
        }
    }
}

/// ウィンドウを壊し始める (WM_DESTROY を送る)。壊し終えたら `done` を返す。
pub(super) fn begin_destroy(win: &mut Windows, env: &mut Env<'_>, at: At, hwnd: u32, done: u32) -> Result<Reply, End> {
    const API: &str = "DestroyWindow";
    let window = match window_or_fail(win, env, at, hwnd, FALSE)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    if window.thread != at.thread {
        return win.fail(env, at.thread, WinError::ACCESS_DENIED, FALSE);
    }
    match window.life {
        Life::Alive => {}
        Life::Creating | Life::Destroying => return Err(unsupported(API, "作成か破棄の途中のウィンドウの破棄")),
    }
    if let Some(window) = win.user.windows.get_mut(&Hwnd(hwnd)) {
        window.life = Life::Destroying;
    }
    send(win, Hwnd(hwnd), WM_UAHDESTROYWINDOW, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd: Hwnd(hwnd), step: DestroyStep::UahDestroy, done })
}

fn destroy_step(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, hwnd: Hwnd, step: DestroyStep, done: u32) -> Result<Reply, End> {
    match step {
        DestroyStep::UahDestroy => {
            if win.user.window(hwnd.0).is_some_and(|window| window.visible) {
                let steps = hide_steps(win, hwnd)?;
                return super::seq::run(win, env, thread, steps, super::seq::Done::Destroy { hwnd, done });
            }
            destroy_hidden(win, hwnd, done)
        }
        DestroyStep::Destroy => send(win, hwnd, WM_NCDESTROY, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd, step: DestroyStep::NcDestroy, done }),
        DestroyStep::NcDestroy => {
            win.user.forget(hwnd).ok_or(state("破棄の途中のウィンドウが無い"))?;
            Ok(Reply::Return(done))
        }
    }
}

/// 見えるウィンドウを壊す前に隠す段 (Windows 実機: 隠してから、活性なら非活性にする)。
fn hide_steps(win: &mut Windows, hwnd: Hwnd) -> Result<Vec<super::seq::Step>, End> {
    use super::seq::{Check, Effect, Param, Send, Step, WindowPos};
    const API: &str = "DestroyWindow";
    const SWP_HIDE: u32 = 0x0097;
    const SWP_HIDDEN: u32 = 0x2000_1897;
    let window = win.user.window(hwnd.0).ok_or(state("壊すウィンドウが無い"))?;
    let rect = window.window;
    let size = [rect.left, rect.top, rect.right.wrapping_sub(rect.left), rect.bottom.wrapping_sub(rect.top)];
    let pos = |rect, flags| Param::Pos(WindowPos { hwnd, after: 0, rect, flags });
    let send = |message, lparam| Step::Send(Send { hwnd, message, wparam: Param::Value(0), lparam, check: Check::Nothing });
    let mut steps = vec![
        send(super::input::WM_WINDOWPOSCHANGING, pos([0; 4], SWP_HIDE)),
        Step::Effect(Effect::Hide(hwnd)),
        send(super::input::WM_WINDOWPOSCHANGED, pos(size, SWP_HIDDEN)),
    ];
    if win.user.desktop.active == Some(hwnd) {
        let others = win.user.windows.iter().any(|(other, entry)| *other != hwnd && entry.visible);
        if others {
            return Err(unsupported(API, "他に見えるウィンドウがあるときの活性のウィンドウの破棄"));
        }
        win.user.desktop.active = None;
        steps.extend(super::input::deactivation_steps(hwnd, super::input::OTHER_APP_THREAD));
    }
    steps.push(Step::Effect(Effect::Arranged));
    Ok(steps)
}

/// 隠したウィンドウの破棄を続ける (WM_DESTROY を送る)。
pub(super) fn destroy_hidden(win: &mut Windows, hwnd: Hwnd, done: u32) -> Result<Reply, End> {
    send(win, hwnd, WM_DESTROY, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd, step: DestroyStep::Destroy, done })
}

/// 手続きが戻った後の続き ([`crate::win::callback`] から)。
pub(crate) fn then(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, then: Then, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    match then {
        Then::Result => Ok(Reply::Return(result)),
        Then::Value(value) => Ok(Reply::Return(value)),
        Then::Wave => crate::win::winmm::api::service(win, env, thread),
        Then::Timer => crate::win::winmm::timer::service(win, env, thread),
        Then::Create { hwnd, step } => create_step(win, hwnd, step, result, contents),
        Then::Destroy { hwnd, step, done } => destroy_step(win, env, thread, hwnd, step, done),
        Then::Sequence => super::seq::returned(win, env, thread, result, contents),
        Then::Retrieve(retrieve) => super::retrieve::returned(win, env, thread, retrieve, result),
        Then::Notify { reason, next, after } => win.notified(env, thread, reason, next, after, result),
    }
}

fn destroy_window(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd]: [u32; 1]) -> Result<Reply, End> {
    begin_destroy(win, env, at, hwnd, TRUE)
}

fn is_window(win: &mut Windows, _: &mut Env<'_>, _: At, [hwnd]: [u32; 1]) -> Result<Reply, End> {
    Ok(Reply::Return(u32::from(win.user.window(hwnd).is_some())))
}

fn get_window_long_a(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, index]: [u32; 2]) -> Result<Reply, End> {
    let window = match window_or_fail(win, env, at, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    let value = match index {
        GWL_WNDPROC => window.proc_addr,
        GWL_HINSTANCE => window.instance,
        GWL_HWNDPARENT | GWL_ID => 0,
        GWL_STYLE => window.style,
        GWL_EXSTYLE => window.ex_style,
        GWL_USERDATA => window.user_data,
        offset => match extra_word(&window.extra, offset) {
            Some(value) => value,
            None => return win.fail(env, at.thread, WinError::INVALID_INDEX, 0),
        },
    };
    Ok(Reply::Return(value))
}

fn extra_word(extra: &[u8], offset: u32) -> Option<u32> {
    let start = usize::try_from(offset).ok()?;
    let bytes: [u8; 4] = extra.get(start..start.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

fn set_window_long_a(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, index, value]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "SetWindowLongA";
    if let Err(reply) = window_or_fail(win, env, at, hwnd, 0)? {
        return Ok(reply);
    }
    let window = win.user.windows.get_mut(&Hwnd(hwnd)).ok_or(state("ウィンドウが無い"))?;
    let old = match index {
        GWL_WNDPROC => core::mem::replace(&mut window.proc_addr, value),
        GWL_USERDATA => core::mem::replace(&mut window.user_data, value),
        GWL_HINSTANCE | GWL_HWNDPARENT | GWL_ID | GWL_STYLE | GWL_EXSTYLE => {
            return Err(unsupported(API, "様式・モジュール・親・番号の書き換え"));
        }
        offset => {
            let Some(old) = extra_word(&window.extra, offset) else {
                return win.fail(env, at.thread, WinError::INVALID_INDEX, 0);
            };
            let start = usize::try_from(offset).map_err(|_| state("追加のバイトの位置"))?;
            if let Some(slot) = window.extra.get_mut(start..start.saturating_add(4)) {
                slot.copy_from_slice(&value.to_le_bytes());
            }
            old
        }
    };
    Ok(Reply::Return(old))
}
