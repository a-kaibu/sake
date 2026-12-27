//! user32 の関数の表と、クラス・ウィンドウの関数。メッセージとタイマの関数は [`super::msg`]。

use sake_num::Clamped;
use sake::win::args::Hinstance;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::abi::{self, Guest};
use super::class::{get_class_info_ex_w, register_class_a, register_class_ex_a, register_class_ex_w, class_name, require_encoding, get_class_info_w, register_class_w};
use super::group::set_active_window;
use super::richedit::get_class_info_ex_a;
use super::create::{create_window_ex_a, create_window_ex_w};
use super::defproc::{def_window_proc_a, def_window_proc_w};
use super::input::send::send_input;
use super::input::api::{get_async_key_state, get_key_state, show_window, show_window_async, translate_message};
use super::input::focus::{get_active_window, get_focus, set_focus};
use super::input::foreground::{get_foreground_window, set_foreground_window};
use super::input::cursor::{clip_cursor, get_cursor_info, get_cursor_pos, set_cursor_pos};
use super::paint::{begin_paint, end_paint, get_dc, get_update_rect, invalidate_rect, redraw_window, release_dc, update_window, window_from_dc, get_window_dc};
use super::msg::{call_window_proc_a, dispatch_message_a, get_message_a, kill_timer, post_message_a, post_thread_message_a, post_quit_message, send_message_a, send_notify_message_a, send_notify_message_w, call_window_proc_w, send_message_timeout_a, send_message_timeout_w, set_timer};
use super::{Encoding, Hwnd, Window, class_key};
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, At, FALSE, TRUE, unsupported};
use sake_gdi32::{draw_focus_rect, fill_rect, frame_rect, invert_rect};
use sake::win::callback::{Arg, Callback, Then};
use sake::win::error::WinError;
use sake::win::{Env, Reply, state};
use kome::ProcessId;

/// 実装している user32 の関数。
pub static APIS: [Api; 61] = [
    row!(User32, "RegisterClassA", register_class_a, crate::frame::FirstUse::BOTH),
    row!(User32, "RegisterClassExA", register_class_ex_a, crate::frame::FirstUse::CALLED),
    row!(User32, "UnregisterClassA", portable unregister_class_a),
    row!(User32, "UnregisterClassW", portable unregister_class_w),
    row!(User32, "GetClassInfoA", get_class_info_a, crate::frame::FirstUse::CALLED),
    row!(User32, "CreateWindowExA", portable create_window_ex_a, crate::frame::FirstUse::CALLED),
    row!(User32, "CreateWindowExW", portable create_window_ex_w, crate::frame::FirstUse::CALLED),
    row!(User32, "DestroyWindow", portable destroy_window),
    row!(User32, "DefWindowProcA", def_window_proc_a),
    row!(User32, "DefWindowProcW", def_window_proc_w),
    row!(User32, "SendMessageA", send_message_a),
    row!(User32, "SendNotifyMessageA", send_notify_message_a),
    row!(User32, "SendNotifyMessageW", send_notify_message_w),
    row!(User32, "SendMessageTimeoutA", send_message_timeout_a),
    row!(User32, "SendMessageTimeoutW", send_message_timeout_w),
    row!(User32, "SetProcessDPIAware", set_process_dpi_aware, crate::frame::FirstUse::CALLED),
    row!(User32, "IsProcessDPIAware", is_process_dpi_aware, crate::frame::FirstUse::CALLED),
    row!(User32, "CallWindowProcW", call_window_proc_w),
    row!(User32, "RegisterClassW", register_class_w, crate::frame::FirstUse::CALLED),
    row!(User32, "GetClassInfoW", get_class_info_w, crate::frame::FirstUse::CALLED),
    row!(User32, "CallWindowProcA", call_window_proc_a),
    row!(User32, "PostMessageA", post_message_a),
    row!(User32, "PostThreadMessageA", post_thread_message_a),
    row!(User32, "GetMessageA", get_message_a),
    row!(User32, "DispatchMessageA", dispatch_message_a),
    row!(User32, "PostQuitMessage", portable post_quit_message),
    row!(User32, "SetTimer", set_timer),
    row!(User32, "KillTimer", kill_timer),
    row!(User32, "FillRect", portable fill_rect, crate::frame::FirstUse::CALLED),
    row!(User32, "FrameRect", portable frame_rect),
    row!(User32, "InvertRect", invert_rect),
    row!(User32, "DrawFocusRect", portable draw_focus_rect),
    row!(User32, "ShowWindow", portable show_window),
    row!(User32, "ShowWindowAsync", portable show_window_async),
    row!(User32, "SetForegroundWindow", portable set_foreground_window),
    row!(User32, "GetForegroundWindow", get_foreground_window),
    row!(User32, "SetActiveWindow", set_active_window),
    row!(User32, "SetFocus", portable set_focus),
    row!(User32, "GetFocus", portable get_focus),
    row!(User32, "GetActiveWindow", portable get_active_window),
    row!(User32, "SetCursorPos", set_cursor_pos, crate::frame::FirstUse::CALLED),
    row!(User32, "ClipCursor", clip_cursor),
    row!(User32, "GetCursorPos", portable get_cursor_pos),
    row!(User32, "GetCursorInfo", get_cursor_info),
    row!(User32, "SendInput", send_input, crate::frame::FirstUse::CALLED),
    row!(User32, "GetKeyState", portable get_key_state),
    row!(User32, "GetAsyncKeyState", get_async_key_state),
    row!(User32, "TranslateMessage", translate_message),
    row!(User32, "WindowFromDC", window_from_dc),
    row!(User32, "GetDC", portable get_dc, crate::frame::FirstUse::BOTH),
    row!(User32, "ReleaseDC", portable release_dc, crate::frame::FirstUse::BOTH),
    row!(User32, "GetWindowDC", portable get_window_dc, crate::frame::FirstUse::BOTH),
    row!(User32, "BeginPaint", begin_paint),
    row!(User32, "EndPaint", end_paint),
    row!(User32, "InvalidateRect", portable invalidate_rect),
    row!(User32, "RedrawWindow", portable redraw_window),
    row!(User32, "GetUpdateRect", get_update_rect),
    row!(User32, "UpdateWindow", portable update_window),
    row!(User32, "RegisterClassExW", register_class_ex_w, crate::frame::FirstUse::CALLED),
    row!(User32, "GetClassInfoExA", get_class_info_ex_a),
    row!(User32, "GetClassInfoExW", get_class_info_ex_w),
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
pub(super) const SIZE_RESTORED: u32 = 0;
/// 名前の長さの上限 (クラスの名前と題名)。
pub(super) const NAME_LIMIT: usize = 256;
/// システムのウィンドウクラスの名前 (大文字)。
pub(super) const SYSTEM_CLASSES: [&[u8]; 9] =
    [b"BUTTON", b"EDIT", b"STATIC", b"LISTBOX", b"COMBOBOX", b"SCROLLBAR", b"MDICLIENT", b"COMBOLBOX", b"#32770"];

/// ゲストの名前 (C の文字列)。HIWORD が 0 ならアトムとして `Err(atom)`。
#[flux_rs::spec(fn(ProcessId, &mut Env, At, &str, u32) -> Result<Result<Result<Vec<u8>, u16>, Reply>, End>)]
pub(crate) fn guest_name(process: ProcessId, env: &mut Env<'_>, at: At, api: &'static str, addr: u32) -> Result<Result<Result<Vec<u8>, u16>, Reply>, End> {
    if addr >> 16 == 0 {
        return Ok(Ok(Err(u16::clamped(addr))));
    }
    Ok(abi::read_name(process, env, Va::new(addr), NAME_LIMIT.saturating_sub(1), unsupported(api, User32Case::NameOver256Bytes)).or_raise(at)?.map(Ok))
}

/// 文脈のスレッドから読む [`guest_name`]。
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Result<Result<Vec<u8>, u16>, Reply>, End>)]
pub(super) fn name(ctx: &mut Ctx<'_, '_, User>, api: &'static str, addr: u32) -> Result<Result<Result<Vec<u8>, u16>, Reply>, End> {
    let at = ctx.at();
    guest_name(ctx.process(), ctx.env(), at, api, addr)
}

/// `hwnd` のウィンドウ。無ければ ERROR_INVALID_WINDOW_HANDLE で `value` を返す。
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32) -> Result<Result<&Window, Reply>, End>)]
pub(super) fn window_or_fail<'w>(ctx: &'w mut Ctx<'_, '_, User>, hwnd: u32, value: u32) -> Result<Result<&'w Window, Reply>, End> {
    if ctx.dll().window(hwnd).is_none() {
        return Ok(Err(super::imewnd::missing(ctx, hwnd, value)?));
    }
    ctx.dll().window(hwnd).map(Ok).ok_or(state("確かめたウィンドウが無い"))
}

/// 呼んだスレッドのウィンドウ `hwnd` か確かめる。無ければ ERROR_INVALID_WINDOW_HANDLE で 0 を返す答え。
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Result<(), Reply>, End>)]
pub(super) fn own_window_or_fail(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: u32) -> Result<Result<(), Reply>, End> {
    let thread = ctx.thread();
    match window_or_fail(ctx, hwnd, 0)? {
        Ok(window) if window.thread != thread => Err(unsupported(api, User32Case::OtherThreadsWindow)),
        Ok(_) => Ok(Ok(())),
        Err(reply) => Ok(Err(reply)),
    }
}

/// ウィンドウの手続きを呼ぶ。手続きは呼ぶ時点のもの (作成の途中で取り替えられていてもよい)。
pub(super) fn send(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, wparam: Arg, lparam: Arg, then: Then) -> Result<Reply, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("送り先のウィンドウが無い"))?;
    Ok(Reply::Call(Callback { target: window.proc_addr, args: procedure_args(hwnd, message, wparam, lparam), then }))
}

/// ウィンドウの手続きの引数。LPARAM は符号つきの番地の幅の値なので、語で渡すなら [`Arg::Signed`] にする。手続きの呼び出しは全てここを通る。
pub(super) fn procedure_args(hwnd: Hwnd, message: u32, wparam: Arg, lparam: Arg) -> Vec<Arg> {
    let lparam = match lparam {
        Arg::Value(value) => Arg::Signed(value),
        other @ (Arg::Pointer(_) | Arg::Block(_) | Arg::Linked { .. } | Arg::Frame(_) | Arg::Cleared { .. } | Arg::Signed(_)) => other,
    };
    vec![Arg::Value(hwnd.0), Arg::Value(message), wparam, lparam]
}

/// # 契約
/// - 拒む: [`unregister_class`] の拒むもの
/// - 後: [`unregister_class`] の A 版 @test(sake::guests wclass::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Hinstance)) -> Result<Reply, End>)]
fn unregister_class_a(ctx: &mut Ctx<'_, '_, User>, args: (Va, Hinstance)) -> Result<Reply, End> {
    unregister_class(ctx, "UnregisterClassA", Encoding::Ansi, args)
}

/// # 契約
/// - 拒む: [`unregister_class`] の拒むもの
/// - 後: [`unregister_class`] の W 版 @test(sake::guests wclass::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Hinstance)) -> Result<Reply, End>)]
fn unregister_class_w(ctx: &mut Ctx<'_, '_, User>, args: (Va, Hinstance)) -> Result<Reply, End> {
    unregister_class(ctx, "UnregisterClassW", Encoding::Wide, args)
}

/// 名前 (`encoding` の文字列) かアトムのクラスを消す。クラスを登録した文字種は問わない。
///
/// # 契約
/// - 拒む: 名前を読めないか、CS_CLASSDC の DC を分け合うクラスなら `End`
/// - 後: 名前が無ければ ERROR_CLASS_DOES_NOT_EXIST、アトムが無ければ ERROR_INVALID_HANDLE、ウィンドウが残っていれば ERROR_CLASS_HAS_WINDOWS で FALSE。他はクラスを消して TRUE @test(sake::guests wclass::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, (Va, Hinstance)) -> Result<Reply, End>)]
fn unregister_class(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, (asked, instance): (Va, Hinstance)) -> Result<Reply, End> {
    let (found, missing) = match class_name(ctx, api, encoding, asked.get())? {
        Ok(Ok(text)) => (ctx.dll().find_class(&class_key(text), instance.0), WinError::CLASS_DOES_NOT_EXIST),
        Ok(Err(atom)) => (ctx.dll().local.classes.get(&atom).filter(|class| class.instance == instance.0).map(|class| class.atom), WinError::INVALID_HANDLE),
        Err(reply) => return Ok(reply),
    };
    let Some(atom) = found else { return ctx.fail(missing, FALSE) };
    let class = ctx.dll().local.classes.get(&atom).ok_or(state("消すクラスが無い"))?;
    if class.windows.alive() {
        return ctx.fail(WinError::CLASS_HAS_WINDOWS, FALSE);
    }
    if ctx.dll().dcs.shares(atom) {
        return Err(unsupported(api, User32Case::ClassDcUnregister));
    }
    ctx.dll_mut().local.drop_class(atom);
    Ok(Reply::Return(TRUE))
}

/// モジュール `instance` に登録した名前 `key` (大文字にした名前) のゲストのクラスのアトム。
///
/// # 契約
/// - 拒む: 当たるゲストのクラスが無く、riched32 が登録した同じ名前の全体のクラスが在れば (全体のクラスを引く使い方は測っていない) `Unsupported`
/// - 後: 当たるゲストのクラスのアトム、無ければ `None` @test(sake::guests richedit::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 整数はアトムとモジュールの値をそのまま渡すだけ
pub(super) fn module_class(ctx: &Ctx<'_, '_, User>, api: &'static str, key: &[u8], instance: u32) -> Result<Option<u16>, End> {
    let found = ctx.dll().find_class(key, instance);
    if found.is_none() && super::richedit::present(ctx, key).is_some() {
        return Err(unsupported(api, User32Case::GlobalClassLookup));
    }
    Ok(found)
}

/// # 契約
/// - 拒む: W で登録したクラス、アトムで問うた NULL のモジュール、[`super::sysclass::fields`] の拒むシステムのクラス、実行ファイルでないモジュールに問うた RichEdit と版 6 のコモンコントロールのクラス、SetClassLongA で替えたアイコンのクラス、メニューの名前のあるクラス、256 バイトを超える名前、WNDCLASSA を書けなければ `End`。名前を読めなければ access violation
/// - 後: モジュールと名前 (大文字と小文字を区別しない) かアトムでクラスを引き、在れば WNDCLASSA (名前のポインタは問うたもの、メニューの名前の無いクラスなので NULL) を書いてアトムを返し、最後のエラーは変えない。ゲストのクラスに無い名前は、モジュールが何でもシステムのクラスを引き ([`super::derived::class::describe`]・[`super::sysclass::fields`])、モジュールの欄は問うたものになる。無ければ WNDCLASSA を書かずに ERROR_CLASS_DOES_NOT_EXIST で 0 @test(the_delphiapp_scenario_translated_matches_windows) @test(sake::guests richview::the_default_host_matches_windows) @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::guests sysclass::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる。ゲストのクラスは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va, Va)) -> Result<Reply, End>)]
fn get_class_info_a(ctx: &mut Ctx<'_, '_, User>, (instance, class_name, wc): (Hinstance, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GetClassInfoA";
    let (instance, class_name, wc) = (instance.0, class_name.get(), wc.get());
    let asked = match name(ctx, API, class_name)? {
        Ok(asked) => asked.map(class_key),
        Err(reply) => return Ok(reply),
    };
    let found = match &asked {
        Ok(key) => ctx.dll().find_class(key, instance),
        Err(_) if instance == 0 => return Err(unsupported(API, User32Case::NullModuleSystemClass)),
        Err(atom) => ctx.dll().local.classes.get(atom).filter(|class| class.instance == instance).map(|class| class.atom),
    };
    let guest = found.and_then(|atom| ctx.dll().local.classes.get(&atom)).filter(|class| class.instance != 0);
    let (fields, atom) = match (guest, asked) {
        (Some(class), _) => {
            require_encoding(API, Encoding::Ansi, class.encoding)?;
            if class.icons.replaced {
                return Err(unsupported(API, User32Case::ClassIconReplaced));
            }
            if class.menu_name.is_some() {
                return Err(unsupported(API, User32Case::ClassMenuNameInfo));
            }
            ([class.style, class.proc_addr, ctx.dll().local.class_extra(class.atom), class.window_extra, class.instance, class.icons.big, class.cursor, class.background, 0, class_name], class.atom)
        }
        (None, Err(_)) => return ctx.fail(WinError::CLASS_DOES_NOT_EXIST, 0),
        (None, Ok(key)) => {
            let known = super::derived::class::Known::named(&key);
            let rich = super::richedit::present(ctx, &key);
            let elsewhere = instance != 0 && instance != ctx.core().image_base;
            if elsewhere && (rich.is_some() || known.is_some() && super::derived::class::common_controls_6(ctx, API)?) {
                return Err(unsupported(API, User32Case::GlobalClassLookup));
            }
            match (known, rich) {
                (Some(class), _) => super::derived::class::describe(ctx, API, class, instance, class_name)?,
                (None, Some(class)) => super::derived::class::describe_rich(ctx, class, instance, class_name)?,
                (None, None) => match super::sysclass::fields(ctx, API, &key, instance, class_name)? {
                    Some(found) => found,
                    None => return ctx.fail(WinError::CLASS_DOES_NOT_EXIST, 0),
                },
            }
        }
    };
    let bytes: Vec<u8> = sake::guest::le_bytes(&fields);
    if abi::write_bytes(ctx.core().process, ctx.env(), Va::new(wc), &bytes).or_fault()?.is_err() {
        return Err(unsupported("GetClassInfoA", User32Case::UnwritableWndClassA));
    }
    Ok(Reply::Return(u32::from(atom)))
}

/// `SetProcessDPIAware()`。
///
/// # 契約
/// - 後: プロセスを DPI を知るものにして TRUE。最後のエラーは変えない (guest/sendtimeout.golden の dpi) @test(sake::guests sendtimeout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
fn set_process_dpi_aware(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    ctx.dll_mut().local.dpi_aware = true;
    Ok(Reply::Return(TRUE))
}

/// `IsProcessDPIAware()`。
///
/// # 契約
/// - 後: [`set_process_dpi_aware`] を呼んでいれば TRUE、他は FALSE。最後のエラーは変えない @test(sake::guests sendtimeout::the_default_host_matches_windows)
/// - 失敗: 何も変えない
fn is_process_dpi_aware(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(u32::from(ctx.dll().local.dpi_aware)))
}

/// 壊し始め、壊し終えたら TRUE を返す。
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn destroy_window(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    super::destroy::begin_destroy(ctx, hwnd.0, TRUE)
}

