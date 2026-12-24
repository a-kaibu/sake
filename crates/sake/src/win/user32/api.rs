//! user32 の関数の表と、クラス・ウィンドウの関数。メッセージとタイマの関数は [`super::msg`]。

use crate::win::args::Hinstance;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use super::class::{get_class_info_ex_w, register_class_a, register_class_ex_a, register_class_ex_w, require_encoding};
use super::richedit::get_class_info_ex_a;
use super::create::{create_window_ex_a, create_window_ex_w};
use super::defproc::{def_window_proc_a, def_window_proc_w};
use super::input::send::send_input;
use super::input::api::{get_async_key_state, get_key_state, show_window, translate_message};
use super::input::focus::{get_active_window, get_focus, set_focus};
use super::input::foreground::{get_foreground_window, set_foreground_window};
use super::input::cursor::{clip_cursor, get_cursor_info, get_cursor_pos, set_cursor_pos};
use super::paint::{begin_paint, end_paint, get_dc, get_update_rect, invalidate_rect, redraw_window, release_dc, update_window, window_from_dc};
use super::msg::{call_window_proc_a, dispatch_message_a, get_message_a, kill_timer, post_message_a, post_thread_message_a, post_quit_message, send_message_a, send_notify_message_a, set_timer};
use super::{Encoding, Hwnd, Window, class_key};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::gdi32::{fill_rect, frame_rect, invert_rect};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows, state};
use kome::{ProcessId, ThreadId};

/// 実装している user32 の関数。
pub static APIS: [Api; 48] = [
    api!(User32, "RegisterClassA", typed register_class_a, crate::win::api::FirstUse::BOTH),
    api!(User32, "RegisterClassExA", typed register_class_ex_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "UnregisterClassA", typed unregister_class_a),
    api!(User32, "GetClassInfoA", typed get_class_info_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "CreateWindowExA", typed create_window_ex_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "CreateWindowExW", typed create_window_ex_w, crate::win::api::FirstUse::CALLED),
    api!(User32, "DestroyWindow", typed destroy_window),
    api!(User32, "DefWindowProcA", typed def_window_proc_a),
    api!(User32, "DefWindowProcW", typed def_window_proc_w),
    api!(User32, "SendMessageA", typed send_message_a),
    api!(User32, "SendNotifyMessageA", typed send_notify_message_a),
    api!(User32, "CallWindowProcA", typed call_window_proc_a),
    api!(User32, "PostMessageA", typed post_message_a),
    api!(User32, "PostThreadMessageA", typed post_thread_message_a),
    api!(User32, "GetMessageA", typed get_message_a),
    api!(User32, "DispatchMessageA", typed dispatch_message_a),
    api!(User32, "PostQuitMessage", typed post_quit_message),
    api!(User32, "SetTimer", typed set_timer),
    api!(User32, "KillTimer", typed kill_timer),
    api!(User32, "FillRect", typed fill_rect, crate::win::api::FirstUse::CALLED),
    api!(User32, "FrameRect", typed frame_rect),
    api!(User32, "InvertRect", typed invert_rect),
    api!(User32, "ShowWindow", typed show_window),
    api!(User32, "SetForegroundWindow", typed set_foreground_window),
    api!(User32, "GetForegroundWindow", typed get_foreground_window),
    api!(User32, "SetFocus", typed set_focus),
    api!(User32, "GetFocus", typed get_focus),
    api!(User32, "GetActiveWindow", typed get_active_window),
    api!(User32, "SetCursorPos", typed set_cursor_pos, crate::win::api::FirstUse::CALLED),
    api!(User32, "ClipCursor", typed clip_cursor),
    api!(User32, "GetCursorPos", typed get_cursor_pos),
    api!(User32, "GetCursorInfo", typed get_cursor_info),
    api!(User32, "SendInput", typed send_input, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetKeyState", typed get_key_state),
    api!(User32, "GetAsyncKeyState", typed get_async_key_state),
    api!(User32, "TranslateMessage", typed translate_message),
    api!(User32, "WindowFromDC", typed window_from_dc),
    api!(User32, "GetDC", typed get_dc, crate::win::api::FirstUse::BOTH),
    api!(User32, "ReleaseDC", typed release_dc, crate::win::api::FirstUse::BOTH),
    api!(User32, "BeginPaint", typed begin_paint),
    api!(User32, "EndPaint", typed end_paint),
    api!(User32, "InvalidateRect", typed invalidate_rect),
    api!(User32, "RedrawWindow", typed redraw_window),
    api!(User32, "GetUpdateRect", typed get_update_rect),
    api!(User32, "UpdateWindow", typed update_window),
    api!(User32, "RegisterClassExW", typed register_class_ex_w, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetClassInfoExA", typed get_class_info_ex_a),
    api!(User32, "GetClassInfoExW", typed get_class_info_ex_w),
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
        return Ok(Ok(Err(u16::try_from(addr).unwrap_or(0))));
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
    Ok(Reply::Call(Callback { target: window.proc_addr, args: vec![Arg::Value(hwnd.0), Arg::Value(message), wparam, lparam], then }))
}

/// 無ければ ERROR_CLASS_DOES_NOT_EXIST、ウィンドウが残っていれば ERROR_CLASS_HAS_WINDOWS で FALSE。他はクラスを消して TRUE。
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Hinstance)) -> Result<Reply, End>)]
fn unregister_class_a(ctx: &mut Ctx<'_, '_, User>, (class_name, instance): (Va, Hinstance)) -> Result<Reply, End> {
    let found = match name(ctx, "UnregisterClassA", class_name.get())? {
        Ok(Ok(text)) => ctx.dll().find_class(&class_key(text), instance.0),
        Ok(Err(atom)) => ctx.dll().local.classes.get(&atom).filter(|class| class.instance == instance.0).map(|class| class.atom),
        Err(reply) => return Ok(reply),
    };
    let Some(atom) = found else { return ctx.fail(WinError::CLASS_DOES_NOT_EXIST, FALSE) };
    let class = ctx.dll().local.classes.get(&atom).ok_or(state("消すクラスが無い"))?;
    require_encoding("UnregisterClassA", Encoding::Ansi, class.encoding)?;
    if class.windows.alive() {
        return ctx.fail(WinError::CLASS_HAS_WINDOWS, FALSE);
    }
    if ctx.dll().dcs.shares(atom) {
        return Err(unsupported("UnregisterClassA", User32Case::ClassDcUnregister));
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
/// - 拒む: W で登録したクラス、NULL のモジュールで問うたアトム、[`super::sysclass::fields`] の拒むシステムのクラス、ゲストのクラスに無い今在る RichEdit のクラスの名前、SetClassLongA で替えたアイコンのクラス、メニューの名前のあるクラス、256 バイトを超える名前、WNDCLASSA を書けなければ `End`。名前を読めなければ access violation
/// - 後: モジュールと名前 (大文字と小文字を区別しない) かアトムでゲストのクラスを、無ければ名前でシステムのクラスを引き、在れば WNDCLASSA (名前のポインタは問うたもの、メニューの名前の無いクラスなので NULL) を書いてアトムを返す。最後のエラーは変えない。無ければ WNDCLASSA を書かずに ERROR_CLASS_DOES_NOT_EXIST で 0 (guest/delphiapp.golden) @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる。クラスは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va, Va)) -> Result<Reply, End>)]
fn get_class_info_a(ctx: &mut Ctx<'_, '_, User>, (instance, class_name, wc): (Hinstance, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GetClassInfoA";
    let found = match name(ctx, API, class_name.get())? {
        Ok(Ok(text)) => {
            let key = class_key(text);
            let own = module_class(ctx, API, &key, instance.0)?;
            if own.is_none() && let Some((atom, fields)) = super::sysclass::fields(ctx, API, &key, instance.0, class_name.get())? {
                return write_class_info(ctx, wc.get(), atom, fields);
            }
            own
        }
        Ok(Err(_)) if instance.0 == 0 => return Err(unsupported(API, User32Case::NullModuleSystemClass)),
        Ok(Err(atom)) => ctx.dll().local.classes.get(&atom).filter(|class| class.instance == instance.0).map(|class| class.atom),
        Err(reply) => return Ok(reply),
    };
    let Some(class) = found.and_then(|atom| ctx.dll().local.classes.get(&atom)) else {
        return ctx.fail(WinError::CLASS_DOES_NOT_EXIST, 0);
    };
    require_encoding(API, Encoding::Ansi, class.encoding)?;
    if class.icon_replaced {
        return Err(unsupported(API, User32Case::ClassIconReplaced));
    }
    if class.menu_name.is_some() {
        return Err(unsupported(API, User32Case::ClassMenuNameInfo));
    }
    let fields = [class.style, class.proc_addr, ctx.dll().local.class_extra(class.atom), class.window_extra, class.instance, class.icon, class.cursor, class.background, 0, class_name.get()];
    let atom = class.atom;
    write_class_info(ctx, wc.get(), atom, fields)
}

/// GetClassInfoA の見つけた答え: WNDCLASSA の 10 語 `fields` を `wc` に書いてアトムを返す。
///
/// # 契約
/// - 拒む: 書けない番地なら `End`
/// - 後: 10 語を書いてアトム。最後のエラーは変えない @test(sake::guests sysclass::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くためにゲストのメモリを借りた後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリへ書くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u16, [u32; 10]) -> Result<Reply, End>)]
fn write_class_info(ctx: &mut Ctx<'_, '_, User>, wc: u32, atom: u16, fields: [u32; 10]) -> Result<Reply, End> {
    let bytes: Vec<u8> = crate::guest::le_bytes(&fields);
    if abi::write_bytes(ctx.core().process, ctx.env(), Va::new(wc), &bytes).or_fault()?.is_err() {
        return Err(unsupported("GetClassInfoA", User32Case::UnwritableWndClassA));
    }
    Ok(Reply::Return(u32::from(atom)))
}

/// 手続きが戻った後の続き ([`crate::win::callback`] から)。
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
        Then::Clipboard(step) => super::clipboard::returned(&mut Ctx::new(win, env, at), *step),
        Then::Destroy { hwnd, step, done } => super::destroy::destroy_step(&mut Ctx::new(win, env, at), thread, hwnd, step, done),
        Then::FromPoint { hwnd, pt } => super::frompoint::answered(&Ctx::new(win, env, at), hwnd, pt, result),
        Then::Dialog { hwnd, step } => super::dialog::step(&mut Ctx::new(win, env, at), thread, hwnd, step, result),
        Then::DefDlg { hwnd, message, wparam, lparam } => super::dialog::def_dlg_returned(&mut Ctx::new(win, env, at), hwnd, message, wparam, lparam, result),
        Then::Sequence => super::seq::returned(&mut Ctx::new(win, env, at), thread, result, contents),
        Then::Enumerate => super::enumerate::returned(&mut Ctx::new(win, env, at), thread, result),
        Then::AcmEnum { target, instance, rest } => crate::win::msacm32::driver::returned(&mut Ctx::new(win, env, at), target, instance, rest, result),
        Then::Acm(job) => crate::win::msacm32::own::run::returned(&mut Ctx::new(win, env, at), *job, result, contents),
        Then::DsoundEnum { target, context, next } => crate::win::dsound::api::enumerate_returned(target, context, next, result),
        Then::D3dEnum { target, context, next } => crate::win::ddraw::d3d::returned(thread, target, context, next, result),
        Then::D3dEnumFormats { target, context, next } => crate::win::ddraw::d3d::returned_formats(thread, target, context, next, result),
        Then::DDrawEnumSurfaces(walk) => crate::win::ddraw::search::enum_surfaces_returned(&mut Ctx::new(win, env, at), walk, result),
        Then::DDrawEnumModes { target, context, next, listing } => crate::win::ddraw::modes::enum_modes_returned(target, context, next, listing, result),
        Then::Mapping(mapping) => crate::win::dwrite::mapchars::source_answered(&mut Ctx::new(win, env, at), mapping, result, contents),
        Then::Turning(turns) => crate::win::dwrite::grips::turned(&mut Ctx::new(win, env, at), turns),
        Then::Sink(sink) => crate::win::dwrite::outline::next_stroke(&mut Ctx::new(win, env, at), sink),
        Then::Texts { target, rest } => Ok(crate::win::kernel32::text_calls::returned(target, rest, result)),
        Then::Reports { target, rest, value } => Ok(crate::win::d3d9::validator::reported(target, rest, value)),
        Then::Visits(visits) => crate::win::dxgi::private::proceed(&mut Ctx::new(win, env, at), visits),
        Then::Fonts => crate::win::gdi32::text::fontlist::returned(&mut win.gdi32, win.core.code_page, thread, result),
        Then::PaletteCount { out } => crate::win::windowscodecs::proxies::counted(&mut Ctx::new(win, env, at), out, result, contents),
        Then::DDrawAttached { target, context } => Ok(crate::win::ddraw::drivers::primary_returned(target, context, result)),
        Then::ImageListRead(reading) => crate::win::comctl32::imagelist::read_returned(&mut Ctx::new(win, env, at), *reading, result, contents),
        Then::ErrorInfo(step) => crate::win::oleaut32::errinfo::returned(&mut Ctx::new(win, env, at), step, result),
        Then::Automation(work) => crate::win::oleaut32::work::returned(&mut Ctx::new(win, env, at), *work, result, contents),
        Then::SheetPage(page) => crate::win::comctl32::sheet::released(&mut Ctx::new(win, env, at), page),
        Then::Mmio(job) => crate::win::winmm::mmio::run::returned(&mut Ctx::new(win, env, at), *job, result, contents),
        Then::Shader(task) => crate::win::d3dcompiler::task::returned(&mut Ctx::new(win, env, at), task, result, contents),
        Then::FlatSize(sizing) => crate::win::comctl32::flat::size_returned(&mut Ctx::new(win, env, at), sizing, result, contents),
        Then::Retrieve(retrieve) => super::retrieve::returned(&mut Ctx::new(win, env, at), thread, retrieve, result),
        Then::Notify { reason, next, after } => win.notified(env, thread, reason, next, after, result),
        Then::Library => crate::win::kernel32::dynamic::returned(&mut Ctx::new(win, env, at), result),
        Then::Fls { pending, done } => crate::win::kernel32::fls::returned(win, env, thread, pending, done),
    }
}

/// 壊し始め、壊し終えたら TRUE を返す。
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn destroy_window(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    super::destroy::begin_destroy(ctx, hwnd.0, TRUE)
}

