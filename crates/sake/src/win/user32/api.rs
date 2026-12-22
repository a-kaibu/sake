//! user32 の関数の表と、クラス・ウィンドウの関数。メッセージとタイマの関数は [`super::msg`]。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use super::class::{get_class_info_ex_w, register_class_a, register_class_ex_a, register_class_ex_w, require_ansi};
use super::group::set_active_window;
use super::richedit::get_class_info_ex_a;
use super::create::create_window_ex_a;
use super::defproc::def_window_proc_a;
use super::input::api::{get_async_key_state, get_active_window, get_focus, get_key_state, send_input, show_window, translate_message};
use super::input::foreground::{get_foreground_window, set_foreground_window};
use super::input::cursor::{clip_cursor, get_cursor_pos, set_cursor_pos};
use super::input::focus::set_focus;
use super::paint::{begin_paint, end_paint, get_dc, invalidate_rect, release_dc, update_window};
use super::msg::{call_window_proc_a, dispatch_message_a, get_message_a, kill_timer, post_message_a, post_quit_message, send_message_a, send_notify_message_a, set_timer, set_window_text_a};
use super::{Hwnd, Window, class_key};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::gdi32::{fill_rect, frame_rect, invert_rect};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows, state};
use kome::{ProcessId, ThreadId};
use crate::win::user32::desktop;

/// 実装している user32 の関数。
pub static APIS: [Api; 46] = [
    api!(User32, "RegisterClassA", register_class_a, crate::win::api::FirstUse::BOTH),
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
    api!(User32, "SendNotifyMessageA", send_notify_message_a),
    api!(User32, "CallWindowProcA", call_window_proc_a),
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
    api!(User32, "SetActiveWindow", set_active_window),
    api!(User32, "SetFocus", set_focus),
    api!(User32, "GetFocus", get_focus),
    api!(User32, "GetActiveWindow", get_active_window),
    api!(User32, "SetCursorPos", set_cursor_pos, crate::win::api::FirstUse::CALLED),
    api!(User32, "ClipCursor", clip_cursor),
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
    api!(User32, "GetClassInfoExA", get_class_info_ex_a),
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
pub(super) const SIZE_RESTORED: u32 = 0;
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

/// 呼んだスレッドのウィンドウ `hwnd` か確かめる。無ければ ERROR_INVALID_WINDOW_HANDLE で 0 を返す答え。
///
/// # 契約
/// - 拒む: 別のスレッドのウィンドウなら `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: 呼んだスレッドのウィンドウなら `Ok(())`。無ければ最後のエラーを ERROR_INVALID_WINDOW_HANDLE にして 0 を返す答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
    let found = match name(ctx, "UnregisterClassA", class_name)? {
        Ok(Ok(text)) => ctx.dll().find_class(&class_key(&text), instance),
        Ok(Err(atom)) => ctx.dll().local.classes.get(&atom).filter(|class| class.instance == instance).map(|class| class.atom),
        Err(reply) => return Ok(reply),
    };
    let Some(atom) = found else { return ctx.fail(WinError::CLASS_DOES_NOT_EXIST, FALSE) };
    let class = ctx.dll().local.classes.get(&atom).ok_or(state("消すクラスが無い"))?;
    require_ansi("UnregisterClassA", class.encoding)?;
    if class.windows.alive() {
        return ctx.fail(WinError::CLASS_HAS_WINDOWS, FALSE);
    }
    ctx.dll_mut().local.classes.remove(&atom);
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
#[flux_rs::spec(fn(&Ctx<User>, &str, &[u8], u32) -> Result<Option<u16>, End>)]
pub(super) fn module_class(ctx: &Ctx<'_, '_, User>, api: &'static str, key: &[u8], instance: u32) -> Result<Option<u16>, End> {
    let found = ctx.dll().find_class(key, instance);
    if found.is_none() && super::richedit::present(ctx, key).is_some() {
        return Err(unsupported(api, User32Case::GlobalClassLookup));
    }
    Ok(found)
}

/// # 契約
/// - 拒む: W で登録したクラス、アトムで問うた NULL のモジュール、答えの分からないシステムのクラス ([`super::derived::class::Known`] の他)、実行ファイルでないモジュールに問うたシステムのクラス、SetClassLongA で替えたアイコンのクラス、メニューの名前のあるクラス、256 バイトを超える名前、WNDCLASSA を書けなければ `End`。名前を読めなければ access violation
/// - 後: モジュールと名前 (大文字と小文字を区別しない) かアトムでクラスを引き、在れば WNDCLASSA (名前のポインタは問うたもの、メニューの名前の無いクラスなので NULL、クラスの追加のバイトは 0) を書いてアトムを返し、最後のエラーは変えない。ゲストのクラスに無い名前は、モジュールが NULL でも実行ファイルでもシステムのクラスを引き ([`super::derived::class::describe`])、モジュールの欄は問うたものになる。無ければ WNDCLASSA を書かずに ERROR_CLASS_DOES_NOT_EXIST で 0 @test(the_delphiapp_scenario_translated_matches_windows) @test(sake::guests richview::the_default_host_matches_windows) @test(sake::guests stdctl::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる。ゲストのクラスは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_class_info_a(ctx: &mut Ctx<'_, '_, User>, (instance, class_name, wc): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetClassInfoA";
    let asked = match name(ctx, API, class_name)? {
        Ok(asked) => asked.map(|text| class_key(&text)),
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
            require_ansi(API, class.encoding)?;
            if class.icons.replaced {
                return Err(unsupported(API, User32Case::ClassIconReplaced));
            }
            if class.menu_name.is_some() {
                return Err(unsupported(API, User32Case::ClassMenuNameInfo));
            }
            ([class.style, class.proc_addr, 0, class.window_extra, class.instance, class.icons.big, class.cursor, class.background, 0, class_name], class.atom)
        }
        (None, Err(_)) => return ctx.fail(WinError::CLASS_DOES_NOT_EXIST, 0),
        (None, Ok(key)) => {
            let known = super::derived::class::Known::named(&key);
            let rich = super::richedit::present(ctx, &key);
            if (known.is_some() || rich.is_some()) && instance != 0 && instance != ctx.core().image_base {
                return Err(unsupported(API, User32Case::GlobalClassLookup));
            }
            match (known, rich) {
                (Some(class), _) => super::derived::class::describe(ctx, API, class, instance, class_name)?,
                (None, Some(class)) => super::derived::class::describe_rich(ctx, class, instance, class_name)?,
                (None, None) if SYSTEM_CLASSES.contains(&key.as_slice()) => return Err(unsupported(API, User32Case::NullModuleSystemClass)),
                (None, None) => return ctx.fail(WinError::CLASS_DOES_NOT_EXIST, 0),
            }
        }
    };
    let bytes: Vec<u8> = crate::guest::le_bytes(&fields);
    if abi::write_bytes(ctx.core().process, ctx.env(), Va::new(wc), &bytes).or_fault()?.is_err() {
        return Err(unsupported(API, User32Case::UnwritableWndClassA));
    }
    Ok(Reply::Return(u32::from(atom)))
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
        Then::Unhandled => Ok(Reply::Return(crate::win::kernel32::exception::unhandled(result))),
        Then::Value(value) => Ok(Reply::Return(value)),
        Then::Painted { hwnd, sender } => super::paint::painted(&mut Ctx::new(win, env, at), hwnd, sender, result),
        Then::Wave => crate::win::winmm::api::service(win, env, thread),
        Then::Timer => crate::win::winmm::timer::service(win, env, thread),
        Then::Create { hwnd, step } => super::create::create_step(&mut Ctx::new(win, env, at), thread, hwnd, step, result, contents),
        Then::Destroy { hwnd, step, done } => super::destroy::destroy_step(&mut Ctx::new(win, env, at), thread, hwnd, step, done),
        Then::Dialog { hwnd, step } => super::dialog::step(&mut Ctx::new(win, env, at), thread, hwnd, step, result),
        Then::DefDlg { hwnd, message, wparam, lparam } => super::dialog::def_dlg_returned(&mut Ctx::new(win, env, at), hwnd, message, wparam, lparam, result),
        Then::Sequence => super::seq::returned(&mut Ctx::new(win, env, at), thread, result, contents),
        Then::Enumerate => super::enumerate::returned(&mut Ctx::new(win, env, at), thread, result),
        Then::AcmEnum { target, instance, next } => crate::win::msacm32::driver::returned(&mut Ctx::new(win, env, at), target, instance, next, result),
        Then::DsoundEnum { target, context, next } => crate::win::dsound::api::enumerate_returned(target, context, next, result),
        Then::D3dEnum { target, context, next } => crate::win::ddraw::d3d::returned(thread, target, context, next, result),
        Then::D3dEnumFormats { target, context, next } => crate::win::ddraw::d3d::returned_formats(thread, target, context, next, result),
        Then::DDrawEnumSurfaces { target, context, rest } => crate::win::ddraw::query::enum_surfaces_returned(win, target, context, rest, result),
        Then::DDrawEnumModes { target, context, next, listing } => crate::win::ddraw::query::enum_modes_returned(target, context, next, listing, result),
        Then::Texts { target, rest } => Ok(crate::win::kernel32::text_calls::returned(target, rest, result)),
        Then::Fonts => crate::win::gdi32::text::fontlist::returned(&mut win.gdi32, win.core.code_page, thread, result),
        Then::ImageListRead(reading) => crate::win::comctl32::imagelist::read_returned(&mut Ctx::new(win, env, at), *reading, result, contents),
        Then::Stream(streaming) => super::derived::stream::returned(&mut Ctx::new(win, env, at), *streaming, result, contents),
        Then::Retrieve(retrieve) => super::retrieve::returned(&mut Ctx::new(win, env, at), thread, retrieve, result),
        Then::Notify { reason, next, after } => win.notified(env, thread, reason, next, after, result),
        Then::Library => crate::win::kernel32::dynamic::returned(&mut Ctx::new(win, env, at), result),
        Then::Fls { pending, done } => crate::win::kernel32::fls::returned(win, env, thread, pending, done),
    }
}

/// # 契約
/// - 拒む: [`super::destroy::begin_destroy`] の拒むもの
/// - 後: 壊し始め、壊し終えたら TRUE を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`super::destroy::begin_destroy`] の失敗
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn destroy_window(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    super::destroy::begin_destroy(ctx, hwnd, TRUE)
}

/// # 契約
/// - 拒む: なし
/// - 後: ウィンドウかデスクトップなら 1、無ければ 0 @test(sake::guests desktopwin::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn is_window(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(u32::from(hwnd == desktop::DESKTOP || ctx.dll().window(hwnd).is_some())))
}

/// GetWindowLongA・SetWindowLongA の番号 `index` が、システムのコントロール (`control`) の追加のバイト (測っていない
/// Windows の内部の欄) を指すか。
///
/// # 契約
/// - 後: コントロールで、GWL_WNDPROC・GWL_HINSTANCE・GWL_HWNDPARENT・GWL_ID・GWL_STYLE・GWL_EXSTYLE・GWL_USERDATA の
///   どれでもない番号なら真 @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_control_extra_bytes)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, bool) -> bool)]
pub(super) const fn control_extra_bytes(index: u32, control: bool) -> bool {
    control && !matches!(index, GWL_WNDPROC | GWL_HINSTANCE | GWL_HWNDPARENT | GWL_ID | GWL_STYLE | GWL_EXSTYLE | GWL_USERDATA)
}

/// # 契約
/// - 拒む: 最後のエラーを書けないか、コントロールの追加のバイトなら `End`。デスクトップの GWL_STYLE・GWL_EXSTYLE の他の番号 (Windows で測っていない) は `Unsupported`
/// - 後: 手続き・モジュール・様式・拡張の様式・利用者の値、子の親と番号 (親の無いウィンドウは 0)、0 以上の位置は追加のバイトの語。デスクトップは [`desktop::desktop_long`] @test(sake::guests desktopwin::the_default_host_matches_windows) @test(sake::guests dialog::the_default_host_matches_windows)。無いウィンドウか範囲の外なら最後のエラーを付けて 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_window_long_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, index): (u32, u32)) -> Result<Reply, End> {
    if hwnd == desktop::DESKTOP {
        return desktop::desktop_long(index).map(Reply::Return).ok_or(unsupported("GetWindowLongA", User32Case::UnmeasuredDesktopLong));
    }
    let window = match window_or_fail(ctx, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    let value = match index {
        GWL_WNDPROC => return Ok(Reply::Return(super::control::edit::shown_proc(ctx, Hwnd(hwnd))?)),
        GWL_HINSTANCE => window.instance,
        GWL_HWNDPARENT => super::family::parent_word(window.family),
        GWL_ID => super::family::id_word(window.family),
        GWL_STYLE => window.style,
        GWL_EXSTYLE => window.ex_style,
        GWL_USERDATA => window.user_data,
        _ if control_extra_bytes(index, matches!(window.role, super::Role::Control(_))) => return Err(unsupported("GetWindowLongA", User32Case::ControlExtraBytes)),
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
/// - 拒む: 測っていない様式 ([`super::place::style::style_rewrite_case`]) と拡張の様式 ([`super::place::style::ex_style_rewrite`]) の変化、モジュール・親・ゲストのクラスの子でないウィンドウの番号・コントロールの追加のバイトの書き換えなら `End`
/// - 後: 手続き・利用者の値・ゲストのクラスの子の番号 (guest/ownedtool.golden の id)・追加のバイトの語を `value` に替え、前の値を返す。様式と拡張の様式は WM_STYLECHANGING と WM_STYLECHANGED を送って前の値を返す。無いウィンドウか範囲の外なら最後のエラーを付けて 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書くか様式の列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn set_window_long_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, index, value): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "SetWindowLongA";
    if let Err(reply) = window_or_fail(ctx, hwnd, 0)? {
        return Ok(reply);
    }
    let window = ctx.dll_mut().windows.get_mut(&Hwnd(hwnd)).ok_or(state("ウィンドウが無い"))?;
    let old = match index {
        GWL_WNDPROC => core::mem::replace(&mut window.proc_addr, value),
        GWL_USERDATA => core::mem::replace(&mut window.user_data, value),
        GWL_STYLE => return super::place::style::set_style(ctx, Hwnd(hwnd), value),
        GWL_EXSTYLE => return super::place::style::set_ex_style(ctx, Hwnd(hwnd), value),
        GWL_ID if window.role.guest_class() && let super::Family::Child { id, .. } = &mut window.family => core::mem::replace(id, value),
        GWL_HINSTANCE | GWL_HWNDPARENT | GWL_ID => {
            return Err(unsupported(API, User32Case::RewriteStyleModuleParentId));
        }
        _ if control_extra_bytes(index, matches!(window.role, super::Role::Control(_))) => return Err(unsupported(API, User32Case::ControlExtraBytes)),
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
