//! user32 の関数の表と、クラス・ウィンドウの関数。メッセージとタイマの関数は [`super::msg`]。

use super::defproc::def_window_proc_a;
use super::input_api::{get_async_key_state, get_cursor_pos, get_focus, get_foreground_window, get_key_state, send_input, set_cursor_pos, set_focus, set_foreground_window, show_window, translate_message};
use super::paint::{begin_paint, end_paint, get_dc, invalidate_rect, release_dc, update_window};
use super::msg::{dispatch_message_a, get_message_a, kill_timer, peek_message_a, post_message_a, post_quit_message, send_message_a, set_timer, set_window_text_a};
use super::{Class, Hwnd, Life, Rect, Window, class_key};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::gdi::{fill_rect, frame_rect, invert_rect};
use crate::win::callback::{Arg, Callback, CreateStep, DestroyStep, Then};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows, access_violation, state};
use kome::ThreadId;
use sake_cpu::integer::low_u16;
use sake_cpu::exec::MemFault;

/// 実装している user32 の関数。
pub static APIS: [Api; 38] = [
    api!("user32", "RegisterClassA", register_class_a, 1),
    api!("user32", "UnregisterClassA", unregister_class_a, 2),
    api!("user32", "GetClassInfoA", get_class_info_a, 3),
    api!("user32", "CreateWindowExA", create_window_ex_a, 12),
    api!("user32", "DestroyWindow", destroy_window, 1),
    api!("user32", "IsWindow", is_window, 1),
    api!("user32", "DefWindowProcA", def_window_proc_a, 4),
    api!("user32", "GetWindowLongA", get_window_long_a, 2),
    api!("user32", "SetWindowLongA", set_window_long_a, 3),
    api!("user32", "SendMessageA", send_message_a, 4),
    api!("user32", "SetWindowTextA", set_window_text_a, 2),
    api!("user32", "PostMessageA", post_message_a, 4),
    api!("user32", "PeekMessageA", peek_message_a, 5),
    api!("user32", "GetMessageA", get_message_a, 4),
    api!("user32", "DispatchMessageA", dispatch_message_a, 1),
    api!("user32", "PostQuitMessage", post_quit_message, 1),
    api!("user32", "SetTimer", set_timer, 4),
    api!("user32", "KillTimer", kill_timer, 2),
    api!("user32", "FillRect", fill_rect, 3),
    api!("user32", "FrameRect", frame_rect, 3),
    api!("user32", "InvertRect", invert_rect, 2),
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
/// WM_GETMINMAXINFO。
pub const WM_GETMINMAXINFO: u32 = 0x0024;
/// WM_UAHDESTROYWINDOW (文書に無い番号。Windows 実機は DestroyWindow の最初に送る)。
pub const WM_UAHDESTROYWINDOW: u32 = 0x0090;
/// WM_USER。
pub const WM_USER: u32 = 0x0400;

/// WS_VISIBLE。
pub const WS_VISIBLE: u32 = 0x1000_0000;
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
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: `addr` からの `N` 個の小さい端の語。途中で読めなければその失敗
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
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
///
/// # 契約
/// - 前: なし
/// - 拒む: 256 バイトを超える名前か、kome の失敗なら `End`
/// - 後: HIWORD が 0 ならアトム、他は NUL の前までの名前。読めなければ access violation の答え
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる。ゲストの状態は変えない
pub(super) fn name(win: &Windows, env: &mut Env<'_>, at: At, _api: &'static str, addr: u32) -> Result<Result<Result<Vec<u8>, u16>, Reply>, End> {
    if addr >> 16 == 0 {
        return Ok(Ok(Err(low_u16(addr))));
    }
    // 実機は長い名前の読み取り自体は止めない — 長さの失敗は呼び出し側の決めること (membad プローブの regclass/regmsg)。
    match env.mem(win.process, |mem| mem.read_c_string(Va::new(addr), 32768))? {
        Ok(Some(text)) => Ok(Ok(Ok(text))),
        // 実機は長い名前を graceful に失敗させる (membad プローブの regclass.longname は 0) —
        // 0 を含む名前は決して照合に一致せず、作っても実害のない名前として扱う。
        Ok(None) => Ok(Ok(Ok(vec![0]))),
        Err(fault) => Ok(Err(Reply::Raise(access_violation(at.eip, fault)))),
    }
}

/// `hwnd` のウィンドウ。無ければ ERROR_INVALID_WINDOW_HANDLE で `value` を返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: そのウィンドウ。無ければ最後のエラーを ERROR_INVALID_WINDOW_HANDLE にして `value` を返す答え
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
pub(super) fn window_or_fail<'w>(win: &'w Windows, env: &mut Env<'_>, at: At, hwnd: u32, value: u32) -> Result<Result<&'w Window, Reply>, End> {
    match win.user.window(hwnd) {
        Some(window) => Ok(Ok(window)),
        None => Ok(Err(win.fail(env, at.thread, WinError::INVALID_WINDOW_HANDLE, value)?)),
    }
}

/// ウィンドウの手続きを呼ぶ。手続きは呼ぶ時点のもの (作成の途中で取り替えられていてもよい)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 送り先のウィンドウが無ければ内部の不変条件の違反
/// - 後: 呼ぶ時点のウィンドウの手続きを (hwnd, message, wparam, lparam) で呼び、戻れば `then` へ続ける答え
/// - 失敗: 何も変えない
pub(super) fn send(win: &Windows, hwnd: Hwnd, message: u32, wparam: Arg, lparam: Arg, then: Then) -> Result<Reply, End> {
    let window = win.user.window(hwnd.0).ok_or(state("送り先のウィンドウが無い"))?;
    Ok(Reply::Call(Callback { target: window.proc_addr, args: vec![Arg::Value(hwnd.0), Arg::Value(message), wparam, lparam], then }))
}

/// # 契約
/// - 前: なし
/// - 拒む: CS_VREDRAW・CS_HREDRAW・CS_DBLCLKS 以外の様式、クラスの追加のバイト、1024 バイトを超えるウィンドウの追加のバイト、メニューの名前、アトムで指定した名前、256 バイトを超える名前なら `End`。アトムが尽きれば `Limit`。読めなければ access violation
/// - 後: 同じモジュールに同じ名前 (大文字と小文字を区別しない) があれば ERROR_CLASS_ALREADY_EXISTS で 0。他は新しいアトムでクラスを登録してアトムを返す
/// - 変える: env, win.user
/// - 失敗: 変えうる env, win.user — WNDCLASSA と名前を読むために借りる。アトムを取った後でクラスを登録する前に止まることは無い
/// - 順序: 名前を確かめてからアトムを取り、クラスを登録する
fn register_class_a(win: &mut Windows, env: &mut Env<'_>, at: At, [wc]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "RegisterClassA";
    let fields = match words::<{ WNDCLASSA_LEN / 4 }>(win, env, wc)? {
        Ok(fields) => fields,
        Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
    };
    let [style, proc_addr, class_extra, window_extra, instance, icon, cursor, background, menu_name, class_name] = fields;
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
    // 実機は長い名前を ERROR_INVALID_PARAMETER で 0 とする (membad プローブの regclass.longname)。
    if text.len() > 255 {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    let key = class_key(&text);
    if win.user.messages.contains_key(&key) {
        return Err(unsupported(API, "登録したメッセージと同じ名前"));
    }
    if win.user.find_class(&key, instance).is_some() {
        return win.fail(env, at.thread, WinError::CLASS_ALREADY_EXISTS, 0);
    }
    let atom = win.user.take_atom().ok_or(End::Limit(kome::Resource::HostMemory))?;
    win.user.classes.insert(atom, Class { key, atom, instance, proc_addr, style, window_extra, icon, icon_replaced: false, background, cursor, windows: 0 });
    Ok(Reply::Return(u32::from(atom)))
}

/// # 契約
/// - 前: なし
/// - 拒む: 256 バイトを超える名前か、kome の失敗なら `End`。読めなければ access violation
/// - 後: 無ければ ERROR_CLASS_DOES_NOT_EXIST、ウィンドウが残っていれば ERROR_CLASS_HAS_WINDOWS で FALSE。他はクラスを消して TRUE
/// - 変える: env, win.user
/// - 失敗: 変えうる env — 名前を読むか最後のエラーを書く途中で止まる。クラスは変えない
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

/// # 契約
/// - 前: なし
/// - 拒む: NULL のモジュール (システムのクラスを問う)、SetClassLongA で替えたアイコンのクラス、256 バイトを超える名前、WNDCLASSA を書けなければ `End`。名前を読めなければ access violation
/// - 後: モジュールと名前 (大文字と小文字を区別しない) かアトムでクラスを引き、在れば WNDCLASSA (名前のポインタは問うたもの、メニューの名前は NULL、クラスの追加のバイトは 0) を書いてアトムを返す。最後のエラーは変えない。無ければ WNDCLASSA を書かずに ERROR_CLASS_DOES_NOT_EXIST で 0 (guest/delphiapp.golden) @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 名前を読むか最後のエラーを書く途中で止まる。クラスは変えない
fn get_class_info_a(win: &mut Windows, env: &mut Env<'_>, at: At, [instance, class_name, wc]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "GetClassInfoA";
    if instance == 0 {
        return Err(unsupported(API, "NULL のモジュール (システムのクラスを問う)"));
    }
    let found = match name(win, env, at, API, class_name)? {
        Ok(Ok(text)) => win.user.find_class(&class_key(&text), instance),
        Ok(Err(atom)) => win.user.classes.get(&atom).filter(|class| class.instance == instance).map(|class| class.atom),
        Err(reply) => return Ok(reply),
    };
    let Some(class) = found.and_then(|atom| win.user.classes.get(&atom)) else {
        return win.fail(env, at.thread, WinError::CLASS_DOES_NOT_EXIST, 0);
    };
    if class.icon_replaced {
        return Err(unsupported(API, "SetClassLongA で替えたアイコンのクラス (実機は別のハンドルを書く)"));
    }
    let fields = [class.style, class.proc_addr, 0, class.window_extra, class.instance, class.icon, class.cursor, class.background, 0, class_name];
    let atom = class.atom;
    let bytes: Vec<u8> = fields.iter().flat_map(|word| word.to_le_bytes()).collect();
    // 実機は書けない出力先を access violation とする (membad プローブの gci.null/wild/ro)。
    if let Err(reply) = crate::win::api::write_guest(win, env, at, wc, &bytes)? {
        return Ok(reply);
    }
    Ok(Reply::Return(u32::from(atom)))
}

/// CREATESTRUCTA に入れる作成の引数: `args` の位置を決めた長方形 `rect` の左上に、拡張の様式を
/// 決めた `ex_style` にしたもの (Windows 実機: 様式と大きさは渡したまま)。
///
/// # 契約
/// - 前: なし
/// - 後: x・y を `rect` の左上、拡張の様式を `ex_style` にし、他はそのままの引数 @test(the_frame_scenario_translated_matches_windows)
fn created(args: [u32; 12], rect: Rect, ex_style: u32) -> [u32; 12] {
    let [_, class, name, style, _, _, cx, cy, parent, menu, instance, param] = args;
    [ex_style, class, name, style, rect.left.cast_unsigned(), rect.top.cast_unsigned(), cx, cy, parent, menu, instance, param]
}

/// CREATESTRUCTA の 48 バイト。
///
/// # 契約
/// - 前: なし
/// - 後: CreateWindowExA の引数を CREATESTRUCTA の欄の順 (lpCreateParams から dwExStyle へ) に並べた 48 バイト
fn create_struct(args: &[u32; 12]) -> Vec<u8> {
    let [ex_style, class, name, style, x, y, cx, cy, parent, menu, instance, param] = *args;
    [param, instance, menu, parent, cy, cx, y, x, style, name, class, ex_style].iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// # 契約
/// - 前: なし
/// - 拒む: [`super::frame::placement`] の拒む様式・位置・大きさ、[`entry_error`] の拒むもの、親・持ち主、ポップアップのメニュー・メニューでないハンドル・他のウィンドウのメニュー、システムのウィンドウクラス、256 バイトを超える名前なら `End`。ウィンドウの番号が尽きれば `Limit`。読めなければ access violation
/// - 後: クラスが無ければ ERROR_CANNOT_FIND_WND_CLASS で 0。他はクラスのウィンドウの数を足し、作成の途中のウィンドウを登録して、[`entry_error`] の最後のエラーを書き、重なるウィンドウには WM_GETMINMAXINFO、ポップアップには WM_NCCREATE を送る @test(sake::createerr createerr::the_default_host_matches_windows)
/// - 変える: env, win.user
/// - 失敗: 変えうる env, win.user — クラスのウィンドウの数を足した後で、ウィンドウの番号が尽きるか、最後のエラーを書くか、手続きが無いと分かって止まる
/// - 順序: クラスの数を足してからウィンドウを登録し、その後で最初のメッセージを送る
fn create_window_ex_a(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 12]) -> Result<Reply, End> {
    const API: &str = "CreateWindowExA";
    let [ex_style, class_name, _title, style, x, y, cx, cy, parent, menu, instance, _param] = args;
    let placement = super::frame::placement(style, ex_style, [x, y, cx, cy])?;
    if parent != 0 {
        return Err(unsupported(API, "親・持ち主の指定"));
    }
    if menu != 0 {
        if !placement.overlapped {
            return Err(unsupported(API, "メニューつきのポップアップ"));
        }
        if win.user.menus.get(menu).is_none() {
            return Err(unsupported(API, "メニューでないメニューのハンドル"));
        }
        if win.user.windows.values().any(|window| window.menu.as_ref().is_some_and(|placed| placed.handle == menu)) {
            return Err(unsupported(API, "他のウィンドウのメニュー"));
        }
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
    let Some(icon) = atom.and_then(|atom| win.user.classes.get(&atom)).map(|class| class.icon) else {
        return win.fail(env, at.thread, WinError::CANNOT_FIND_WND_CLASS, 0);
    };
    let entry_error = entry_error(win, API, icon, placement.overlapped)?;
    let Some(class) = atom.and_then(|atom| win.user.classes.get_mut(&atom)) else {
        return win.fail(env, at.thread, WinError::CANNOT_FIND_WND_CLASS, 0);
    };
    class.windows = class.windows.saturating_add(1);
    let (atom, proc_addr, extra) = (class.atom, class.proc_addr, class.window_extra);
    let hwnd = win.user.take_hwnd().ok_or(End::Limit(kome::Resource::HostMemory))?;
    let rect = placement.rect;
    let window = Window {
        atom,
        thread: at.thread,
        proc_addr,
        style: placement.style,
        ex_style: placement.ex_style,
        instance,
        window: rect,
        client: rect,
        text: Vec::new(),
        user_data: 0,
        extra: vec![0; crate::guest::host_len(extra)],
        life: Life::Creating,
        visible: false,
        update: crate::win::gdi::surface::Region::default(),
        erase: false,
        unerased: false,
        surface: Vec::new(),
        drawn: false,
        size_pending: placement.overlapped,
        props: Vec::new(),
        menu: (menu != 0).then(|| super::menu::WindowMenu { handle: menu, items: Vec::new() }),
        big_icon: 0,
        system_menu: None,
        frame_changed: false,
    };
    win.user.windows.insert(hwnd, window);
    let args = created(args, rect, placement.ex_style);
    win.user.creating.insert(hwnd, args);
    if let Some(error) = entry_error {
        win.set_last_error(env, at.thread, error)?;
    }
    if placement.overlapped {
        let insets = super::frame::insets(placement.style, placement.ex_style, false);
        let info = super::frame::min_max(insets);
        return send(win, hwnd, WM_GETMINMAXINFO, Arg::Value(0), Arg::Block(info), Then::Create { hwnd, step: CreateStep::MinMax });
    }
    send(win, hwnd, WM_NCCREATE, Arg::Value(0), Arg::Block(create_struct(&args)), Then::Create { hwnd, step: CreateStep::NcCreate })
}

/// CreateWindowExA が最初のメッセージの前に書く最後のエラー (Windows 実機 guest/createerr・iconerr・iconfirst・
/// iconadjust・oncepopup・onceadjust・oncemetrics.golden)。IDI_APPLICATION のアイコンのクラスの重なるウィンドウは
/// ERROR_INVALID_HANDLE にし、続けて (ポップアップも) プロセスで最初の GetSystemMetrics の準備を共にし、まだなら 0 にする。資源の
/// アイコンとアイコンの無いクラスは準備の他に変えない。
///
/// # 契約
/// - 前: なし
/// - 拒む: 測っていないクラスのアイコン、[`super::frame::MetricsOnce::first`] の拒むものなら `End`
/// - 後: 書く最後のエラー (書かなければ `None`) @test(sake::iconerr iconerr::the_default_host_matches_windows) @test(sake::iconfirst iconfirst::the_default_host_matches_windows) @test(sake::iconadjust iconadjust::the_default_host_matches_windows) @test(sake::oncepopup oncepopup::the_default_host_matches_windows)
/// - 変える: win.user
/// - 失敗: 何も変えない
fn entry_error(win: &mut Windows, api: &'static str, icon: u32, overlapped: bool) -> Result<Option<WinError>, End> {
    let system = super::icons::shared_icon(super::cursor::Hcursor(icon));
    let known = icon == 0 || system == Some(IDI_APPLICATION) || super::rescursor::is_loaded_icon(win, super::cursor::Hcursor(icon));
    if !known {
        return Err(unsupported(api, "測っていないクラスのアイコン"));
    }
    if win.user.metrics.first(api)? {
        return Ok(Some(WinError::SUCCESS));
    }
    Ok((overlapped && system.is_some()).then_some(WinError::INVALID_HANDLE))
}

/// IDI_APPLICATION。
const IDI_APPLICATION: u32 = 32512;

/// CreateWindowExA の続き: 戻ってきたメッセージ `step` の結果 `result` を受け、次を送る。
///
/// # 契約
/// - 前: なし
/// - 拒む: WM_NCCREATE が 0 か WM_CREATE が -1 を返せば `End`。作成の途中のウィンドウか引数が無いか、MINMAXINFO が 40 バイトか WM_NCCALCSIZE の長方形が 16 バイトでなければ内部の不変条件の違反
/// - 後: (重なるウィンドウは WM_GETMINMAXINFO の答えの範囲に大きさを収めてから) WM_NCCREATE、WM_NCCALCSIZE、WM_CREATE、(ポップアップだけ) WM_SIZE と WM_MOVE を Windows と同じ順で一つずつ送り、WM_NCCALCSIZE の答えをクライアントの長方形にする。スレッドに他のウィンドウが無ければ WM_NCCREATE が戻った後で最後のエラーを 0 にする。最後のメッセージが戻ればウィンドウを生かし、作成の引数を忘れてハンドルを返す
/// - 変える: env, win.user
/// - 失敗: 変えうる env, win.user — 大きさか WM_NCCALCSIZE の答えをウィンドウに入れた後で手続きが無いと分かるか、最後のエラーを書く途中で止まる
/// - 順序: (WM_GETMINMAXINFO →) WM_NCCREATE → WM_NCCALCSIZE → WM_CREATE (→ WM_SIZE → WM_MOVE)
fn create_step(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, hwnd: Hwnd, step: CreateStep, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    const API: &str = "CreateWindowExA";
    let args = *win.user.creating.get(&hwnd).ok_or(state("作成の途中のウィンドウの引数が無い"))?;
    let window = win.user.windows.get_mut(&hwnd).ok_or(state("作成の途中のウィンドウが無い"))?;
    let next = |step| Then::Create { hwnd, step };
    match step {
        CreateStep::MinMax => {
            let rect = contents.first().and_then(|info| super::frame::track(window.window, info)).ok_or(state("WM_GETMINMAXINFO の MINMAXINFO"))?;
            window.window = rect;
            window.client = rect;
            send(win, hwnd, WM_NCCREATE, Arg::Value(0), Arg::Block(create_struct(&args)), next(CreateStep::NcCreate))
        }
        CreateStep::NcCreate => {
            if result == 0 {
                return Err(unsupported(API, "WM_NCCREATE か WM_CREATE が作成を拒む"));
            }
            let rect = window.window.bytes().to_vec();
            // スレッドの最初のウィンドウ (他のウィンドウが無い) は、WM_NCCREATE の後、WM_NCCALCSIZE の前に最後のエラーが 0 になる
            // (Windows 実機 guest/createerr.golden: 題名の欄のあるウィンドウもポップアップも。二つ目は 0 にならない)。
            let alone = !win.user.windows.iter().any(|(other, entry)| *other != hwnd && entry.thread == thread);
            if alone {
                win.set_last_error(env, thread, WinError::SUCCESS)?;
            }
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
            if window.size_pending {
                return Ok(created_window(win, hwnd));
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
        CreateStep::Move => Ok(created_window(win, hwnd)),
    }
}

/// 作成を終える: ウィンドウを生かし、作成の引数を忘れてハンドルを返す。
///
/// # 契約
/// - 前: なし
/// - 後: ウィンドウがあれば生かし、作成の引数を忘れて、ハンドルを返す答え @test(the_frame_scenario_translated_matches_windows)
/// - 変える: win.user
/// - 失敗: 何も変えない
fn created_window(win: &mut Windows, hwnd: Hwnd) -> Reply {
    if let Some(window) = win.user.windows.get_mut(&hwnd) {
        window.life = Life::Alive;
    }
    win.user.creating.remove(&hwnd);
    Reply::Return(hwnd.0)
}

/// ウィンドウを壊し始める (WM_DESTROY を送る)。壊し終えたら `done` を返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: 作成か破棄の途中のウィンドウなら `End`
/// - 後: 無ければ ERROR_INVALID_WINDOW_HANDLE、別のスレッドのなら ERROR_ACCESS_DENIED で FALSE。他は破棄の途中にして最後のエラーを 0 にし、WM_UAHDESTROYWINDOW を送る @test(sake::createerr createerr::the_default_host_matches_windows)
/// - 変える: env, win.user
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる。破棄の途中にした後で最後のエラーを書くか、手続きが無いと分かる (内部の不変条件の違反)
/// - 順序: 破棄の途中にし、最後のエラーを 0 にしてから WM_UAHDESTROYWINDOW を送る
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
    // 壊し始めると、WM_UAHDESTROYWINDOW の前に最後のエラーが 0 になる (Windows 実機 guest/createerr.golden・menuicon.golden・showframed.golden)。
    win.set_last_error(env, at.thread, WinError::SUCCESS)?;
    send(win, Hwnd(hwnd), WM_UAHDESTROYWINDOW, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd: Hwnd(hwnd), step: DestroyStep::UahDestroy, done })
}

/// # 契約
/// - 前: なし
/// - 拒む: 破棄の途中のウィンドウが無ければ内部の不変条件の違反。隠す段の拒むもの
/// - 後: WM_UAHDESTROYWINDOW の後、見えれば隠す列を始め、隠れていれば WM_DESTROY を送る。WM_DESTROY の後は WM_NCDESTROY を送り、その後でウィンドウを忘れて `done` を返す
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 隠す列を始める途中で止まる
/// - 順序: 隠す → WM_DESTROY → WM_NCDESTROY → 忘れる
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
            let window = win.user.forget(hwnd).ok_or(state("破棄の途中のウィンドウが無い"))?;
            super::atoms::release_props(win, &window.props);
            Ok(Reply::Return(done))
        }
    }
}

/// 見えるウィンドウを壊す前に隠す段 (Windows 実機: 隠してから、活性なら非活性にする)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 他に見えるウィンドウがあるときの活性のウィンドウなら `End`。ウィンドウが無ければ内部の不変条件の違反
/// - 後: WM_WINDOWPOSCHANGING・隠す・WM_WINDOWPOSCHANGED の段。活性なら活性を外して、前面なら非活性化の段を、前面でなければフォーカスだけを外す段を足す。最後に並べ直しの段
/// - 変える: win.user
/// - 失敗: 何も変えない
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
        let behind = win.user.desktop.behind;
        win.user.desktop.active = None;
        win.user.desktop.behind = false;
        // 前面でない活性のウィンドウは、非活性化のメッセージを送らずにフォーカスだけを外す (Windows 実機 guest/showframed.golden)。
        if behind {
            steps.push(Step::DropFocus);
        } else {
            steps.extend(super::input::deactivation_steps(hwnd, super::input::OTHER_APP_THREAD));
        }
    }
    steps.push(Step::Effect(Effect::Arranged));
    Ok(steps)
}

/// 隠したウィンドウの破棄を続ける (WM_DESTROY を送る)。
///
/// # 契約
/// - 前: なし
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: WM_DESTROY を送り、戻れば WM_NCDESTROY へ続ける答え
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn destroy_hidden(win: &mut Windows, hwnd: Hwnd, done: u32) -> Result<Reply, End> {
    send(win, hwnd, WM_DESTROY, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd, step: DestroyStep::Destroy, done })
}

/// 手続きが戻った後の続き ([`crate::win::callback`] から)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 続きの各々の拒むもの
/// - 後: 手続きの戻りを、`then` が名指す続き (値を返す、音・時計の続き、作成・破棄の段、列、取り出し、知らせ) へ渡した答え
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 続きの各々の失敗
pub(crate) fn then(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, then: Then, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    match then {
        Then::Result => Ok(Reply::Return(result)),
        Then::Value(value) => Ok(Reply::Return(value)),
        Then::Wave => crate::win::winmm::api::service(win, env, thread),
        Then::Timer => crate::win::winmm::timer::service(win, env, thread),
        Then::Create { hwnd, step } => create_step(win, env, thread, hwnd, step, result, contents),
        Then::Destroy { hwnd, step, done } => destroy_step(win, env, thread, hwnd, step, done),
        Then::Sequence => super::seq::returned(win, env, thread, result, contents),
        Then::Enumerate => super::enumerate::returned(win, thread, result),
        Then::DsoundEnum { target, ctx, next } => crate::win::dsound::api::enumerate_returned(win, env, thread, target, ctx, next, result),
        Then::D3dEnum { target, ctx, next } => crate::win::ddraw::d3d::returned(win, env, thread, target, ctx, next, result),
        Then::D3dEnumFormats { target, ctx, next } => crate::win::ddraw::d3d::returned_formats(win, env, thread, target, ctx, next, result),
        Then::DDrawEnumSurfaces { target, ctx, rest } => crate::win::ddraw::query::enum_surfaces_returned(win, env, target, ctx, rest, result),
        Then::DDrawEnumModes { target, ctx, next, modes } => crate::win::ddraw::query::enum_modes_returned(win, env, target, ctx, next, modes, result),
        Then::Fonts => crate::win::gdi::fontlist::returned(win, thread, result),
        Then::Retrieve(retrieve) => super::retrieve::returned(win, env, thread, retrieve, result),
        Then::Notify { reason, next, after } => win.notified(env, thread, reason, next, after, result),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: `begin_destroy` の拒むもの
/// - 後: 壊し始め、壊し終えたら TRUE を返す
/// - 変える: env, win.user
/// - 失敗: 変えうる env — `begin_destroy` の失敗
fn destroy_window(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd]: [u32; 1]) -> Result<Reply, End> {
    begin_destroy(win, env, at, hwnd, TRUE)
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: ウィンドウがあれば 1、無ければ 0
/// - 変える: なし
fn is_window(win: &mut Windows, _: &mut Env<'_>, _: At, [hwnd]: [u32; 1]) -> Result<Reply, End> {
    Ok(Reply::Return(u32::from(win.user.window(hwnd).is_some())))
}

/// # 契約
/// - 前: なし
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 手続き・モジュール・様式・拡張の様式・利用者の値、親と番号は 0、0 以上の位置は追加のバイトの語。無いウィンドウか範囲の外なら最後のエラーを付けて 0
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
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

/// # 契約
/// - 前: なし
/// - 拒む: `offset` から 4 バイトが追加のバイトの外なら `None`
/// - 後: その位置の小さい端の語
fn extra_word(extra: &[u8], offset: u32) -> Option<u32> {
    let start = usize::try_from(offset).ok()?;
    let bytes: [u8; 4] = extra.get(start..start.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

/// # 契約
/// - 前: なし
/// - 拒む: 今と違う様式、拡張の様式・モジュール・親・番号の書き換えなら `End`
/// - 後: 手続き・利用者の値・追加のバイトの語を `value` に替え、前の値を返す。今と同じ様式は WM_STYLECHANGING と WM_STYLECHANGED を送って前の値を返す。無いウィンドウか範囲の外なら最後のエラーを付けて 0
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 最後のエラーを書くか様式の列を始める途中で止まる
fn set_window_long_a(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, index, value]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "SetWindowLongA";
    if let Err(reply) = window_or_fail(win, env, at, hwnd, 0)? {
        return Ok(reply);
    }
    let window = win.user.windows.get_mut(&Hwnd(hwnd)).ok_or(state("ウィンドウが無い"))?;
    let old = match index {
        GWL_WNDPROC => core::mem::replace(&mut window.proc_addr, value),
        GWL_USERDATA => core::mem::replace(&mut window.user_data, value),
        GWL_STYLE => return super::place::set_style(win, env, at, Hwnd(hwnd), value),
        GWL_HINSTANCE | GWL_HWNDPARENT | GWL_ID | GWL_EXSTYLE => {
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
