//! user32 の関数の表と、クラス・ウィンドウの関数。メッセージとタイマの関数は [`super::msg`]。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use super::class::{get_class_info_ex_w, register_class_a, register_class_ex_a, register_class_ex_w, require_ansi};
use super::defproc::def_window_proc_a;
use super::input::api::{get_async_key_state, get_cursor_pos, get_focus, get_foreground_window, get_key_state, send_input, set_cursor_pos, set_focus, set_foreground_window, show_window, translate_message};
use super::paint::{begin_paint, end_paint, get_dc, invalidate_rect, release_dc, update_window};
use super::msg::{dispatch_message_a, get_message_a, kill_timer, post_message_a, post_quit_message, send_message_a, set_timer, set_window_text_a};
use super::{Hwnd, Life, Rect, Window, class_key};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::gdi32::{fill_rect, frame_rect, invert_rect};
use crate::win::callback::{Arg, Callback, CreateStep, DestroyStep, Then};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows, state};
use kome::{ProcessId, ThreadId};

/// 実装している user32 の関数。
pub static APIS: [Api; 40] = [
    api!(User32, "RegisterClassA", register_class_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "RegisterClassExA", register_class_ex_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "UnregisterClassA", unregister_class_a),
    api!(User32, "GetClassInfoA", get_class_info_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "CreateWindowExA", create_window_ex_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "DestroyWindow", destroy_window),
    api!(User32, "IsWindow", is_window),
    api!(User32, "DefWindowProcA", def_window_proc_a),
    api!(User32, "GetWindowLongA", get_window_long_a),
    api!(User32, "SetWindowLongA", set_window_long_a),
    api!(User32, "SendMessageA", send_message_a),
    api!(User32, "SetWindowTextA", set_window_text_a),
    api!(User32, "PostMessageA", post_message_a),
    api!(User32, "GetMessageA", get_message_a),
    api!(User32, "DispatchMessageA", dispatch_message_a),
    api!(User32, "PostQuitMessage", post_quit_message),
    api!(User32, "SetTimer", set_timer),
    api!(User32, "KillTimer", kill_timer),
    api!(User32, "FillRect", fill_rect, crate::win::api::FirstUse::CALLED),
    api!(User32, "FrameRect", frame_rect),
    api!(User32, "InvertRect", invert_rect),
    api!(User32, "ShowWindow", show_window),
    api!(User32, "SetForegroundWindow", set_foreground_window),
    api!(User32, "GetForegroundWindow", get_foreground_window),
    api!(User32, "SetFocus", set_focus),
    api!(User32, "GetFocus", get_focus),
    api!(User32, "SetCursorPos", set_cursor_pos, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetCursorPos", get_cursor_pos),
    api!(User32, "SendInput", send_input, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetKeyState", get_key_state),
    api!(User32, "GetAsyncKeyState", get_async_key_state),
    api!(User32, "TranslateMessage", translate_message),
    api!(User32, "GetDC", get_dc, crate::win::api::FirstUse::BOTH),
    api!(User32, "ReleaseDC", release_dc, crate::win::api::FirstUse::BOTH),
    api!(User32, "BeginPaint", begin_paint),
    api!(User32, "EndPaint", end_paint),
    api!(User32, "InvalidateRect", invalidate_rect),
    api!(User32, "UpdateWindow", update_window),
    api!(User32, "RegisterClassExW", register_class_ex_w),
    api!(User32, "GetClassInfoExW", get_class_info_ex_w),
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
/// SIZE_RESTORED。
const SIZE_RESTORED: u32 = 0;
/// 名前の長さの上限 (クラスの名前と題名)。
pub(super) const NAME_LIMIT: usize = 256;
/// GWL_* の番号。
const GWL_WNDPROC: u32 = (-4i32).cast_unsigned();
const GWL_HINSTANCE: u32 = (-6i32).cast_unsigned();
const GWL_HWNDPARENT: u32 = (-8i32).cast_unsigned();
const GWL_ID: u32 = (-12i32).cast_unsigned();
const GWL_STYLE: u32 = (-16i32).cast_unsigned();
const GWL_EXSTYLE: u32 = (-20i32).cast_unsigned();
const GWL_USERDATA: u32 = (-21i32).cast_unsigned();
/// システムのウィンドウクラスの名前 (大文字)。
pub(super) const SYSTEM_CLASSES: [&[u8]; 9] =
    [b"BUTTON", b"EDIT", b"STATIC", b"LISTBOX", b"COMBOBOX", b"SCROLLBAR", b"MDICLIENT", b"COMBOLBOX", b"#32770"];

/// ゲストの名前 (C の文字列)。HIWORD が 0 ならアトムとして `Err(atom)`。
///
/// # 契約
/// - 拒む: 256 バイトを超える名前か、kome の失敗なら `End`
/// - 後: HIWORD が 0 ならアトム、他は NUL の前までの名前。読めなければ access violation の答え
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, At, &str, u32) -> Result<Result<Result<Vec<u8>, u16>, Reply>, End>)]
pub(crate) fn guest_name(process: ProcessId, env: &mut Env<'_>, at: At, api: &'static str, addr: u32) -> Result<Result<Result<Vec<u8>, u16>, Reply>, End> {
    if addr >> 16 == 0 {
        return Ok(Ok(Err(u16::try_from(addr).unwrap_or(0))));
    }
    Ok(abi::read_name(process, env, Va::new(addr), NAME_LIMIT.saturating_sub(1), unsupported(api, User32Case::NameOver256Bytes)).or_raise(at)?.map(Ok))
}

/// 文脈のスレッドから読む [`guest_name`]。
///
/// # 契約
/// - 拒む: [`guest_name`] の拒むもの
/// - 後: [`guest_name`] と同じ
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Result<Result<Vec<u8>, u16>, Reply>, End>)]
pub(super) fn name(ctx: &mut Ctx<'_, '_, User>, api: &'static str, addr: u32) -> Result<Result<Result<Vec<u8>, u16>, Reply>, End> {
    let at = ctx.at();
    guest_name(ctx.process(), ctx.env(), at, api, addr)
}

/// `hwnd` のウィンドウ。無ければ ERROR_INVALID_WINDOW_HANDLE で `value` を返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: そのウィンドウ。無ければ最後のエラーを ERROR_INVALID_WINDOW_HANDLE にして `value` を返す答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32) -> Result<Result<&Window, Reply>, End>)]
pub(super) fn window_or_fail<'w>(ctx: &'w mut Ctx<'_, '_, User>, hwnd: u32, value: u32) -> Result<Result<&'w Window, Reply>, End> {
    if ctx.dll().window(hwnd).is_none() {
        return Ok(Err(ctx.fail(WinError::INVALID_WINDOW_HANDLE, value)?));
    }
    ctx.dll().window(hwnd).map(Ok).ok_or(state("確かめたウィンドウが無い"))
}

/// ウィンドウの手続きを呼ぶ。手続きは呼ぶ時点のもの (作成の途中で取り替えられていてもよい)。
///
/// # 契約
/// - 拒む: 送り先のウィンドウが無ければ内部の不変条件の違反
/// - 後: 呼ぶ時点のウィンドウの手続きを (hwnd, message, wparam, lparam) で呼び、戻れば `then` へ続ける答え
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd, u32, Arg, Arg, Then) -> Result<Reply, End>)]
pub(super) fn send(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, wparam: Arg, lparam: Arg, then: Then) -> Result<Reply, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("送り先のウィンドウが無い"))?;
    Ok(Reply::Call(Callback { target: window.proc_addr, args: vec![Arg::Value(hwnd.0), Arg::Value(message), wparam, lparam], then }))
}

/// # 契約
/// - 拒む: W で登録したクラス、256 バイトを超える名前か、kome の失敗なら `End`。読めなければ access violation
/// - 後: 無ければ ERROR_CLASS_DOES_NOT_EXIST、ウィンドウが残っていれば ERROR_CLASS_HAS_WINDOWS で FALSE。他はクラスを消して TRUE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる。クラスは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn unregister_class_a(ctx: &mut Ctx<'_, '_, User>, (class_name, instance): (u32, u32)) -> Result<Reply, End> {
    let _at = ctx.at();
    let found = match name(ctx, "UnregisterClassA", class_name)? {
        Ok(Ok(text)) => ctx.dll().find_class(&class_key(&text), instance),
        Ok(Err(atom)) => ctx.dll().classes.get(&atom).filter(|class| class.instance == instance).map(|class| class.atom),
        Err(reply) => return Ok(reply),
    };
    let Some(atom) = found else { return ctx.fail(WinError::CLASS_DOES_NOT_EXIST, FALSE) };
    let class = ctx.dll().classes.get(&atom).ok_or(state("消すクラスが無い"))?;
    require_ansi("UnregisterClassA", class.encoding)?;
    if class.windows > 0 {
        return ctx.fail(WinError::CLASS_HAS_WINDOWS, FALSE);
    }
    ctx.dll_mut().classes.remove(&atom);
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: W で登録したクラス、NULL のモジュール (システムのクラスを問う)、SetClassLongA で替えたアイコンのクラス、256 バイトを超える名前、WNDCLASSA を書けなければ `End`。名前を読めなければ access violation
/// - 後: モジュールと名前 (大文字と小文字を区別しない) かアトムでクラスを引き、在れば WNDCLASSA (名前のポインタは問うたもの、メニューの名前は NULL、クラスの追加のバイトは 0) を書いてアトムを返す。最後のエラーは変えない。無ければ WNDCLASSA を書かずに ERROR_CLASS_DOES_NOT_EXIST で 0 (guest/delphiapp.golden) @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる。クラスは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_class_info_a(ctx: &mut Ctx<'_, '_, User>, (instance, class_name, wc): (u32, u32, u32)) -> Result<Reply, End> {
    let _at = ctx.at();
    const API: &str = "GetClassInfoA";
    if instance == 0 {
        return Err(unsupported(API, User32Case::NullModuleSystemClass));
    }
    let found = match name(ctx, API, class_name)? {
        Ok(Ok(text)) => ctx.dll().find_class(&class_key(&text), instance),
        Ok(Err(atom)) => ctx.dll().classes.get(&atom).filter(|class| class.instance == instance).map(|class| class.atom),
        Err(reply) => return Ok(reply),
    };
    let Some(class) = found.and_then(|atom| ctx.dll().classes.get(&atom)) else {
        return ctx.fail(WinError::CLASS_DOES_NOT_EXIST, 0);
    };
    require_ansi(API, class.encoding)?;
    if class.icon_replaced {
        return Err(unsupported(API, User32Case::ClassIconReplaced));
    }
    let fields = [class.style, class.proc_addr, 0, class.window_extra, class.instance, class.icon, class.cursor, class.background, 0, class_name];
    let atom = class.atom;
    let bytes: Vec<u8> = fields.iter().flat_map(|word| word.to_le_bytes()).collect();
    if abi::write_bytes(ctx.core().process, ctx.env(), Va::new(wc), &bytes).or_fault()?.is_err() {
        return Err(unsupported(API, User32Case::UnwritableWndClassA));
    }
    Ok(Reply::Return(u32::from(atom)))
}

/// CREATESTRUCTA に入れる作成の引数: `args` の位置を決めた長方形 `rect` の左上に、拡張の様式を
/// 決めた `ex_style` にしたもの (Windows 実機: 様式と大きさは渡したまま)。
///
/// # 契約
/// - 後: x・y を `rect` の左上、拡張の様式を `ex_style` にし、他はそのままの引数 @test(the_frame_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn([u32; 12], Rect, u32) -> [u32; 12])]
const fn created(args: [u32; 12], rect: Rect, ex_style: u32) -> [u32; 12] {
    let [_, class, name, style, _, _, cx, cy, parent, menu, instance, param] = args;
    [ex_style, class, name, style, rect.left.cast_unsigned(), rect.top.cast_unsigned(), cx, cy, parent, menu, instance, param]
}

/// CREATESTRUCTA の 48 バイト。
///
/// # 契約
/// - 後: CreateWindowExA の引数を CREATESTRUCTA の欄の順 (lpCreateParams から dwExStyle へ) に並べた 48 バイト
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u32; 12]) -> Vec<u8>)]
fn create_struct(args: &[u32; 12]) -> Vec<u8> {
    let [ex_style, class, name, style, x, y, cx, cy, parent, menu, instance, param] = *args;
    [param, instance, menu, parent, cy, cx, y, x, style, name, class, ex_style].iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// # 契約
/// - 拒む: W で登録したクラス、[`super::frame::placement`] の拒む様式・位置・大きさ、[`entry_error`] の拒むもの、親・持ち主、ポップアップのメニュー・メニューでないハンドル・他のウィンドウのメニュー、システムのウィンドウクラス、256 バイトを超える名前なら `End`。ウィンドウの番号が尽きれば `Limit`。読めなければ access violation
/// - 後: クラスが無ければ ERROR_CANNOT_FIND_WND_CLASS で 0。他はクラスのウィンドウの数を足し、作成の途中のウィンドウを登録して、[`entry_error`] の最後のエラーを書き、重なるウィンドウには WM_GETMINMAXINFO、ポップアップには WM_NCCREATE を送る @test(sake::guests createerr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — クラスのウィンドウの数を足した後で、ウィンドウの番号が尽きるか、最後のエラーを書くか、手続きが無いと分かって止まる
/// - 順序: クラスの数を足してからウィンドウを登録し、その後で最初のメッセージを送る
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 12]) -> Result<Reply, End>)]
fn create_window_ex_a(ctx: &mut Ctx<'_, '_, User>, args: [u32; 12]) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "CreateWindowExA";
    let [ex_style, class_name, _title, style, x, y, cx, cy, parent, menu, instance, _param] = args;
    let placement = super::frame::placement(style, ex_style, [x, y, cx, cy])?;
    if parent != 0 {
        return Err(unsupported(API, User32Case::ParentOrOwner));
    }
    if menu != 0 {
        if !placement.overlapped {
            return Err(unsupported(API, User32Case::PopupWithMenu));
        }
        if ctx.dll().menus.get(menu).is_none() {
            return Err(unsupported(API, User32Case::NotMenuMenuHandle));
        }
        if ctx.dll().windows.values().any(|window| window.menu.as_ref().is_some_and(|placed| placed.handle == menu)) {
            return Err(unsupported(API, User32Case::OtherWindowMenu));
        }
    }
    let atom = match name(ctx, API, class_name)? {
        Ok(Ok(text)) => {
            let key = class_key(&text);
            if SYSTEM_CLASSES.contains(&key.as_slice()) {
                return Err(unsupported(API, User32Case::SystemClass));
            }
            ctx.dll().find_class(&key, instance)
        }
        Ok(Err(atom)) if atom < super::FIRST_ATOM => return Err(unsupported(API, User32Case::SystemClass)),
        Ok(Err(atom)) => ctx.dll().classes.get(&atom).map(|class| class.atom),
        Err(reply) => return Ok(reply),
    };
    let Some(class) = atom.and_then(|atom| ctx.dll().classes.get(&atom)) else {
        return ctx.fail(WinError::CANNOT_FIND_WND_CLASS, 0);
    };
    require_ansi(API, class.encoding)?;
    let icon = class.icon;
    let entry_error = entry_error(ctx, API, icon, placement.overlapped)?;
    let Some(class) = atom.and_then(|atom| ctx.dll_mut().classes.get_mut(&atom)) else {
        return ctx.fail(WinError::CANNOT_FIND_WND_CLASS, 0);
    };
    class.windows = class.windows.saturating_add(1);
    let (atom, proc_addr, extra) = (class.atom, class.proc_addr, class.window_extra);
    let hwnd = ctx.dll_mut().take_hwnd().ok_or(End::Limit(kome::Resource::HostMemory))?;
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
        update: crate::win::gdi32::surface::Region::default(),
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
        family: super::Family::Top,
        children: Vec::new(),
        role: super::Role::Guest,
    };
    ctx.dll_mut().windows.insert(hwnd, window);
    let args = created(args, rect, placement.ex_style);
    ctx.dll_mut().creating.insert(hwnd, args);
    if let Some(error) = entry_error {
        ctx.set_last_error(error)?;
    }
    if placement.overlapped {
        let insets = super::frame::insets(API, placement.style, placement.ex_style, false)?;
        let info = super::frame::min_max(insets);
        return send(ctx, hwnd, WM_GETMINMAXINFO, Arg::Value(0), Arg::Block(info), Then::Create { hwnd, step: CreateStep::MinMax });
    }
    send(ctx, hwnd, WM_NCCREATE, Arg::Value(0), Arg::Block(create_struct(&args)), Then::Create { hwnd, step: CreateStep::NcCreate })
}

/// CreateWindowExA が最初のメッセージの前に書く最後のエラー (Windows 実機 guest/createerr・iconerr・iconfirst・
/// iconadjust・oncepopup・onceadjust・oncemetrics.golden)。IDI_APPLICATION のアイコンのクラスの重なるウィンドウは
/// ERROR_INVALID_HANDLE にし、続けて (ポップアップも) プロセスで最初の GetSystemMetrics の準備を共にし、まだなら 0 にする。資源の
/// アイコンとアイコンの無いクラスは準備の他に変えない。
///
/// # 契約
/// - 拒む: 測っていないクラスのアイコン、[`super::frame::MetricsOnce::first`] の拒むものなら `End`
/// - 後: 書く最後のエラー (書かなければ `None`) @test(sake::guests iconerr::the_default_host_matches_windows) @test(sake::guests iconfirst::the_default_host_matches_windows) @test(sake::guests iconadjust::the_default_host_matches_windows) @test(sake::guests oncepopup::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, bool) -> Result<Option<WinError>, End>)]
fn entry_error(ctx: &mut Ctx<'_, '_, User>, api: &'static str, icon: u32, overlapped: bool) -> Result<Option<WinError>, End> {
    let system = super::icons::shared_icon(super::cursor::Hcursor(icon));
    let known = icon == 0 || system == Some(IDI_APPLICATION) || super::rescursor::is_loaded_icon(ctx.dll(), super::cursor::Hcursor(icon));
    if !known {
        return Err(unsupported(api, User32Case::UnmeasuredClassIcon));
    }
    if ctx.dll_mut().metrics.first(api)? {
        return Ok(Some(WinError::SUCCESS));
    }
    Ok((overlapped && system.is_some()).then_some(WinError::INVALID_HANDLE))
}

/// IDI_APPLICATION。
const IDI_APPLICATION: u32 = 32512;

/// CreateWindowExA の続き: 戻ってきたメッセージ `step` の結果 `result` を受け、次を送る。
///
/// # 契約
/// - 拒む: WM_NCCREATE が 0 か WM_CREATE が -1 を返せば `End`。作成の途中のウィンドウか引数が無いか、MINMAXINFO が 40 バイトか WM_NCCALCSIZE の長方形が 16 バイトでなければ内部の不変条件の違反
/// - 後: (重なるウィンドウは WM_GETMINMAXINFO の答えの範囲に大きさを収めてから) WM_NCCREATE、WM_NCCALCSIZE、WM_CREATE、(ポップアップだけ) WM_SIZE と WM_MOVE を Windows と同じ順で一つずつ送り、WM_NCCALCSIZE の答えをクライアントの長方形にする。スレッドに他のウィンドウが無ければ WM_NCCREATE が戻った後で最後のエラーを 0 にする。最後のメッセージが戻ればウィンドウを生かし、作成の引数を忘れてハンドルを返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 大きさか WM_NCCALCSIZE の答えをウィンドウに入れた後で手続きが無いと分かるか、最後のエラーを書く途中で止まる
/// - 順序: (WM_GETMINMAXINFO →) WM_NCCREATE → WM_NCCALCSIZE → WM_CREATE (→ WM_SIZE → WM_MOVE)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Hwnd, CreateStep, u32, &[Vec<u8>]) -> Result<Reply, End>)]
fn create_step(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, step: CreateStep, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    const API: &str = "CreateWindowExA";
    let args = *ctx.dll().creating.get(&hwnd).ok_or(state("作成の途中のウィンドウの引数が無い"))?;
    let window = ctx.dll_mut().windows.get_mut(&hwnd).ok_or(state("作成の途中のウィンドウが無い"))?;
    let next = |step| Then::Create { hwnd, step };
    match step {
        CreateStep::MinMax => {
            let rect = contents.first().and_then(|info| super::frame::track(window.window, info)).ok_or(state("WM_GETMINMAXINFO の MINMAXINFO"))?;
            window.window = rect;
            window.client = rect;
            send(ctx, hwnd, WM_NCCREATE, Arg::Value(0), Arg::Block(create_struct(&args)), next(CreateStep::NcCreate))
        }
        CreateStep::NcCreate => {
            if result == 0 {
                return Err(unsupported(API, User32Case::CreateRefused));
            }
            let rect = window.window.bytes().to_vec();
            // スレッドの最初のウィンドウ (他のウィンドウが無い) は、WM_NCCREATE の後、WM_NCCALCSIZE の前に最後のエラーが 0 になる
            // (Windows 実機 guest/createerr.golden: 題名の欄のあるウィンドウもポップアップも。二つ目は 0 にならない)。
            let alone = !ctx.dll().windows.iter().any(|(other, entry)| *other != hwnd && entry.thread == thread);
            if alone {
                ctx.set_last_error(WinError::SUCCESS)?;
            }
            send(ctx, hwnd, WM_NCCALCSIZE, Arg::Value(0), Arg::Block(rect), next(CreateStep::NcCalcSize))
        }
        CreateStep::NcCalcSize => {
            let bytes: [u8; 16] = contents.first().and_then(|bytes| bytes.as_slice().try_into().ok()).ok_or(state("WM_NCCALCSIZE の長方形"))?;
            window.client = Rect::from_bytes(bytes);
            send(ctx, hwnd, WM_CREATE, Arg::Value(0), Arg::Block(create_struct(&args)), next(CreateStep::Create))
        }
        CreateStep::Create => {
            if result == u32::MAX {
                return Err(unsupported(API, User32Case::CreateRefused));
            }
            if window.size_pending {
                return Ok(created_window(ctx, hwnd));
            }
            let (width, height) = window.client.size();
            let size = (height & 0xFFFF) << 16 | (width & 0xFFFF);
            send(ctx, hwnd, WM_SIZE, Arg::Value(SIZE_RESTORED), Arg::Value(size), next(CreateStep::Size))
        }
        CreateStep::Size => {
            let low = |value: i32| value.cast_unsigned() & 0xFFFF;
            let origin = low(window.client.top) << 16 | low(window.client.left);
            send(ctx, hwnd, WM_MOVE, Arg::Value(0), Arg::Value(origin), next(CreateStep::Move))
        }
        CreateStep::Move => Ok(created_window(ctx, hwnd)),
    }
}

/// 作成を終える: ウィンドウを生かし、作成の引数を忘れてハンドルを返す。
///
/// # 契約
/// - 後: ウィンドウがあれば生かし、作成の引数を忘れて、ハンドルを返す答え @test(the_frame_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
fn created_window(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Reply {
    if let Some(window) = ctx.dll_mut().windows.get_mut(&hwnd) {
        window.life = Life::Alive;
    }
    ctx.dll_mut().creating.remove(&hwnd);
    Reply::Return(hwnd.0)
}

/// ウィンドウを壊し始める (WM_DESTROY を送る)。壊し終えたら `done` を返す。
///
/// # 契約
/// - 拒む: 作成か破棄の途中のウィンドウなら `End`
/// - 後: 無ければ ERROR_INVALID_WINDOW_HANDLE、別のスレッドのなら ERROR_ACCESS_DENIED で FALSE。他は破棄の途中にして最後のエラーを 0 にし、WM_UAHDESTROYWINDOW を送る @test(sake::guests createerr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる。破棄の途中にした後で最後のエラーを書くか、手続きが無いと分かる (内部の不変条件の違反)
/// - 順序: 破棄の途中にし、最後のエラーを 0 にしてから WM_UAHDESTROYWINDOW を送る
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32) -> Result<Reply, End>)]
pub(super) fn begin_destroy(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, done: u32) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "DestroyWindow";
    let window = match window_or_fail(ctx, hwnd, FALSE)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    if window.thread != at.thread {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    match window.life {
        Life::Alive => {}
        Life::Creating | Life::Destroying => return Err(unsupported(API, User32Case::DestroyDyingWindow)),
    }
    if let Some(window) = ctx.dll_mut().windows.get_mut(&Hwnd(hwnd)) {
        window.life = Life::Destroying;
    }
    // 壊し始めると、WM_UAHDESTROYWINDOW の前に最後のエラーが 0 になる (Windows 実機 guest/createerr.golden・menuicon.golden・showframed.golden)。
    ctx.set_last_error(WinError::SUCCESS)?;
    send(ctx, Hwnd(hwnd), WM_UAHDESTROYWINDOW, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd: Hwnd(hwnd), step: DestroyStep::UahDestroy, done })
}

/// # 契約
/// - 拒む: 破棄の途中のウィンドウが無ければ内部の不変条件の違反。隠す段の拒むもの
/// - 後: WM_UAHDESTROYWINDOW の後、見えれば隠す列を始め、隠れていれば WM_DESTROY を送る。WM_DESTROY の後は WM_NCDESTROY を送り、その後でウィンドウを忘れて `done` を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 隠す列を始める途中で止まる
/// - 順序: 隠す → WM_DESTROY → WM_NCDESTROY → 忘れる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Hwnd, DestroyStep, u32) -> Result<Reply, End>)]
fn destroy_step(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, step: DestroyStep, done: u32) -> Result<Reply, End> {
    match step {
        DestroyStep::UahDestroy => {
            if ctx.dll().window(hwnd.0).is_some_and(|window| window.visible) {
                let steps = hide_steps(ctx, hwnd)?;
                return super::seq::run(ctx, thread, steps, super::seq::Done::Destroy { hwnd, done });
            }
            destroy_hidden(ctx, hwnd, done)
        }
        DestroyStep::Destroy => destroy_child(ctx, hwnd, 0, done),
        DestroyStep::ChildDestroy(index) => destroy_child(ctx, hwnd, index.saturating_add(1), done),
        DestroyStep::ChildNcDestroy => {
            let leaf = super::family::first_leaf(ctx.dll(), hwnd).ok_or(state("壊した子孫が無い"))?;
            let window = ctx.dll_mut().forget(leaf).ok_or(state("壊した子孫が無い"))?;
            super::needs::release_props(ctx, &window.props);
            nc_destroy_next(ctx, hwnd, done)
        }
        DestroyStep::NcDestroy => {
            let window = ctx.dll_mut().forget(hwnd).ok_or(state("破棄の途中のウィンドウが無い"))?;
            super::needs::release_props(ctx, &window.props);
            Ok(Reply::Return(done))
        }
    }
}

/// 子孫の WM_DESTROY を親が先の順に送る (`index` 番目から)。送り終えたら子孫の WM_NCDESTROY へ移る (Windows: 親の WM_DESTROY の後で
/// 子孫の WM_DESTROY、子孫の WM_NCDESTROY を子が先の順に送ってから親の WM_NCDESTROY)。
///
/// # 契約
/// - 拒む: なし
/// - 後: `index` 番目の子孫があれば破棄の途中にして WM_DESTROY を送り、無ければ [`nc_destroy_next`] @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
fn destroy_child(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, index: u32, done: u32) -> Result<Reply, End> {
    let doomed = super::family::descendants(ctx.dll(), hwnd);
    let Some(child) = usize::try_from(index).ok().and_then(|at| doomed.get(at)).copied() else {
        return nc_destroy_next(ctx, hwnd, done);
    };
    if let Some(window) = ctx.dll_mut().windows.get_mut(&child) {
        window.life = Life::Destroying;
    }
    send(ctx, child, WM_DESTROY, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd, step: DestroyStep::ChildDestroy(index), done })
}

/// 子を持たない最初の子孫へ WM_NCDESTROY を送る。子孫が無ければ `hwnd` へ送る。
///
/// # 契約
/// - 後: 子孫があればその WM_NCDESTROY、無ければ `hwnd` の WM_NCDESTROY を送る答え @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn nc_destroy_next(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, done: u32) -> Result<Reply, End> {
    match super::family::first_leaf(ctx.dll(), hwnd) {
        Some(leaf) => send(ctx, leaf, WM_NCDESTROY, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd, step: DestroyStep::ChildNcDestroy, done }),
        None => send(ctx, hwnd, WM_NCDESTROY, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd, step: DestroyStep::NcDestroy, done }),
    }
}

/// 見えるウィンドウを壊す前に隠す段 (Windows 実機: 隠してから、活性なら非活性にする)。
///
/// # 契約
/// - 拒む: 他に見えるウィンドウがあるときの活性のウィンドウなら `End`。ウィンドウが無ければ内部の不変条件の違反
/// - 後: WM_WINDOWPOSCHANGING・隠す・WM_WINDOWPOSCHANGED の段。活性なら活性を外して、前面なら非活性化の段を、前面でなければフォーカスだけを外す段を足す。最後に並べ直しの段
/// - 変える: ctx
/// - 失敗: 何も変えない
fn hide_steps(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Vec<super::seq::Step>, End> {
    use super::seq::{Check, Effect, Param, Send, Step, WindowPos};
    const API: &str = "DestroyWindow";
    const SWP_HIDE: u32 = 0x0097;
    const SWP_HIDDEN: u32 = 0x2000_1897;
    let window = ctx.dll().window(hwnd.0).ok_or(state("壊すウィンドウが無い"))?;
    let rect = window.window;
    let size = [rect.left, rect.top, rect.right.wrapping_sub(rect.left), rect.bottom.wrapping_sub(rect.top)];
    let pos = |rect, flags| Param::Pos(WindowPos { hwnd, after: 0, rect, flags });
    let send = |message, lparam| Step::Send(Send { hwnd, message, wparam: Param::Value(0), lparam, check: Check::Nothing });
    let mut steps = vec![
        send(super::input::WM_WINDOWPOSCHANGING, pos([0; 4], SWP_HIDE)),
        Step::Effect(Effect::Hide(hwnd)),
        send(super::input::WM_WINDOWPOSCHANGED, pos(size, SWP_HIDDEN)),
    ];
    if ctx.dll().desktop.active == Some(hwnd) {
        let others = ctx.dll().windows.iter().any(|(other, entry)| *other != hwnd && entry.family == super::Family::Top && entry.visible);
        if others {
            return Err(unsupported(API, User32Case::DestroyActiveWithOthers));
        }
        let behind = ctx.dll().desktop.behind;
        ctx.dll_mut().desktop.active = None;
        ctx.dll_mut().desktop.behind = false;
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
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: WM_DESTROY を送り、戻れば WM_NCDESTROY へ続ける答え
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn destroy_hidden(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, done: u32) -> Result<Reply, End> {
    send(ctx, hwnd, WM_DESTROY, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd, step: DestroyStep::Destroy, done })
}

/// 手続きが戻った後の続き ([`crate::win::callback`] から)。
///
/// # 契約
/// - 拒む: 続きの各々の拒むもの
/// - 後: 手続きの戻りを、`then` が名指す続き (値を返す、音・時計の続き、作成・破棄の段、列、取り出し、知らせ) へ渡した答え。user32 の続きの文脈の位置はスレッドの今の EIP
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 続きの各々の失敗
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, ThreadId, Then, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(crate) fn then(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, then: Then, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let at = At { thread, eip: win.cpu(thread).map_or(0, |cpu| cpu.eip) };
    match then {
        Then::Result => Ok(Reply::Return(result)),
        Then::Value(value) => Ok(Reply::Return(value)),
        Then::Wave => crate::win::winmm::api::service(win, env, thread),
        Then::Timer => crate::win::winmm::timer::service(win, env, thread),
        Then::Create { hwnd, step } => create_step(&mut Ctx::new(win, env, at), thread, hwnd, step, result, contents),
        Then::Destroy { hwnd, step, done } => destroy_step(&mut Ctx::new(win, env, at), thread, hwnd, step, done),
        Then::Dialog { hwnd, step } => super::dialog::step(&mut Ctx::new(win, env, at), thread, hwnd, step, result),
        Then::DefDlg { hwnd, message, wparam, lparam } => super::dialog::def_dlg_returned(&mut Ctx::new(win, env, at), hwnd, message, wparam, lparam, result),
        Then::Sequence => super::seq::returned(&mut Ctx::new(win, env, at), thread, result, contents),
        Then::Enumerate => super::enumerate::returned(&mut Ctx::new(win, env, at), thread, result),
        Then::DsoundEnum { target, context, next } => crate::win::dsound::api::enumerate_returned(target, context, next, result),
        Then::D3dEnum { target, context, next } => crate::win::ddraw::d3d::returned(thread, target, context, next, result),
        Then::D3dEnumFormats { target, context, next } => crate::win::ddraw::d3d::returned_formats(thread, target, context, next, result),
        Then::DDrawEnumSurfaces { target, context, rest } => crate::win::ddraw::query::enum_surfaces_returned(win, target, context, rest, result),
        Then::DDrawEnumModes { target, context, next } => crate::win::ddraw::query::enum_modes_returned(target, context, next, result),
        Then::Texts { target, rest } => Ok(crate::win::kernel32::text_calls::returned(target, rest, result)),
        Then::Fonts => crate::win::gdi32::text::fontlist::returned(&mut win.gdi32, win.core.code_page, thread, result),
        Then::Retrieve(retrieve) => super::retrieve::returned(&mut Ctx::new(win, env, at), thread, retrieve, result),
        Then::Notify { reason, next, after } => win.notified(env, thread, reason, next, after, result),
        Then::Fls { pending, done } => crate::win::kernel32::fls::returned(win, env, thread, pending, done),
    }
}

/// # 契約
/// - 拒む: `begin_destroy` の拒むもの
/// - 後: 壊し始め、壊し終えたら TRUE を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `begin_destroy` の失敗
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn destroy_window(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    let _at = ctx.at();
    begin_destroy(ctx, hwnd, TRUE)
}

/// # 契約
/// - 拒む: なし
/// - 後: ウィンドウがあれば 1、無ければ 0
/// - 変える: なし
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn is_window(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(u32::from(ctx.dll().window(hwnd).is_some())))
}

/// # 契約
/// - 拒む: 最後のエラーを書けないか、コントロールの追加のバイトなら `End`
/// - 後: 手続き・モジュール・様式・拡張の様式・利用者の値、子の親と番号 (親の無いウィンドウは 0)、0 以上の位置は追加のバイトの語。無いウィンドウか範囲の外なら最後のエラーを付けて 0 @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_window_long_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, index): (u32, u32)) -> Result<Reply, End> {
    let _at = ctx.at();
    let window = match window_or_fail(ctx, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    let value = match index {
        GWL_WNDPROC => window.proc_addr,
        GWL_HINSTANCE => window.instance,
        GWL_HWNDPARENT => match window.family {
            super::Family::Child { parent, .. } => parent.0,
            super::Family::Top => 0,
        },
        GWL_ID => match window.family {
            super::Family::Child { id, .. } => id,
            super::Family::Top => 0,
        },
        GWL_STYLE => window.style,
        GWL_EXSTYLE => window.ex_style,
        GWL_USERDATA => window.user_data,
        _ if matches!(window.role, super::Role::Control(_)) => return Err(unsupported("GetWindowLongA", User32Case::ControlExtraBytes)),
        offset => match extra_word(&window.extra, offset) {
            Some(value) => value,
            None => return ctx.fail(WinError::INVALID_INDEX, 0),
        },
    };
    Ok(Reply::Return(value))
}

/// # 契約
/// - 拒む: `offset` から 4 バイトが追加のバイトの外なら `None`
/// - 後: その位置の小さい端の語
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], u32) -> Option<u32>)]
fn extra_word(extra: &[u8], offset: u32) -> Option<u32> {
    let start = usize::try_from(offset).ok()?;
    let bytes: [u8; 4] = extra.get(start..start.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

/// # 契約
/// - 拒む: 今と違う様式、拡張の様式・モジュール・親・番号・コントロールの追加のバイトの書き換えなら `End`
/// - 後: 手続き・利用者の値・追加のバイトの語を `value` に替え、前の値を返す。今と同じ様式は WM_STYLECHANGING と WM_STYLECHANGED を送って前の値を返す。無いウィンドウか範囲の外なら最後のエラーを付けて 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書くか様式の列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn set_window_long_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, index, value): (u32, u32, u32)) -> Result<Reply, End> {
    let _at = ctx.at();
    const API: &str = "SetWindowLongA";
    if let Err(reply) = window_or_fail(ctx, hwnd, 0)? {
        return Ok(reply);
    }
    let window = ctx.dll_mut().windows.get_mut(&Hwnd(hwnd)).ok_or(state("ウィンドウが無い"))?;
    let old = match index {
        GWL_WNDPROC => core::mem::replace(&mut window.proc_addr, value),
        GWL_USERDATA => core::mem::replace(&mut window.user_data, value),
        GWL_STYLE => return super::place::set_style(ctx, Hwnd(hwnd), value),
        GWL_HINSTANCE | GWL_HWNDPARENT | GWL_ID | GWL_EXSTYLE => {
            return Err(unsupported(API, User32Case::RewriteStyleModuleParentId));
        }
        _ if matches!(window.role, super::Role::Control(_)) => return Err(unsupported(API, User32Case::ControlExtraBytes)),
        offset => {
            let Some(old) = extra_word(&window.extra, offset) else {
                return ctx.fail(WinError::INVALID_INDEX, 0);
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
