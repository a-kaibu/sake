//! user32 の関数の表と、クラス・ウィンドウの関数。メッセージとタイマの関数は [`super::msg`]。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use super::class::{self, get_class_info_ex_w, register_class_a, register_class_ex_a, register_class_ex_w, require_encoding};
use super::richedit::get_class_info_ex_a;
use super::defproc::{def_window_proc_a, def_window_proc_w};
use super::input::api::{get_async_key_state, get_cursor_pos, get_focus, get_foreground_window, get_key_state, send_input, set_cursor_pos, set_focus, set_foreground_window, show_window, translate_message};
use super::paint::{begin_paint, end_paint, get_dc, invalidate_rect, release_dc, update_window, window_from_dc};
use super::msg::{call_window_proc_a, dispatch_message_a, get_message_a, kill_timer, post_message_a, post_quit_message, send_message_a, set_timer};
use super::{Encoding, Hwnd, Life, Rect, Window, class_key};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::gdi32::{fill_rect, frame_rect, invert_rect};
use crate::win::callback::{Arg, Callback, CreateStep, Then};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows, state};
use kome::{ProcessId, ThreadId};
use crate::win::user32::desktop;

/// 実装している user32 の関数。
pub static APIS: [Api; 46] = [
    api!(User32, "RegisterClassA", register_class_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "RegisterClassExA", register_class_ex_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "UnregisterClassA", unregister_class_a),
    api!(User32, "GetClassInfoA", get_class_info_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "CreateWindowExA", create_window_ex_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "CreateWindowExW", create_window_ex_w, crate::win::api::FirstUse::CALLED),
    api!(User32, "DestroyWindow", destroy_window),
    api!(User32, "IsWindow", is_window),
    api!(User32, "DefWindowProcA", def_window_proc_a),
    api!(User32, "DefWindowProcW", def_window_proc_w),
    api!(User32, "GetWindowLongA", get_window_long_a),
    api!(User32, "GetWindowLongW", get_window_long_w),
    api!(User32, "SetWindowLongA", set_window_long_a),
    api!(User32, "SetWindowLongW", set_window_long_w),
    api!(User32, "SendMessageA", send_message_a),
    api!(User32, "CallWindowProcA", call_window_proc_a),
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
    api!(User32, "WindowFromDC", window_from_dc),
    api!(User32, "GetDC", get_dc, crate::win::api::FirstUse::BOTH),
    api!(User32, "ReleaseDC", release_dc, crate::win::api::FirstUse::BOTH),
    api!(User32, "BeginPaint", begin_paint),
    api!(User32, "EndPaint", end_paint),
    api!(User32, "InvalidateRect", invalidate_rect),
    api!(User32, "UpdateWindow", update_window),
    api!(User32, "RegisterClassExW", register_class_ex_w, crate::win::api::FirstUse::CALLED),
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
const SIZE_RESTORED: u32 = 0;
/// 名前の長さの上限 (クラスの名前と題名)。
pub(super) const NAME_LIMIT: usize = 256;
/// WS_CHILD。
const WS_CHILD: u32 = 0x4000_0000;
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
    let found = match name(ctx, "UnregisterClassA", class_name)? {
        Ok(Ok(text)) => ctx.dll().find_class(&class_key(&text), instance),
        Ok(Err(atom)) => ctx.dll().classes.get(&atom).filter(|class| class.instance == instance).map(|class| class.atom),
        Err(reply) => return Ok(reply),
    };
    let Some(atom) = found else { return ctx.fail(WinError::CLASS_DOES_NOT_EXIST, FALSE) };
    let class = ctx.dll().classes.get(&atom).ok_or(state("消すクラスが無い"))?;
    require_encoding("UnregisterClassA", Encoding::Ansi, class.encoding)?;
    if class.windows > 0 {
        return ctx.fail(WinError::CLASS_HAS_WINDOWS, FALSE);
    }
    if ctx.dll().dcs.values().any(|dc| dc.kind == super::paint::DcKind::Class(atom)) {
        return Err(unsupported("UnregisterClassA", User32Case::ClassDcUnregister));
    }
    ctx.dll_mut().classes.remove(&atom);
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
fn module_class(ctx: &Ctx<'_, '_, User>, api: &'static str, key: &[u8], instance: u32) -> Result<Option<u16>, End> {
    let found = ctx.dll().find_class(key, instance);
    if found.is_none() && super::richedit::present(ctx, key).is_some() {
        return Err(unsupported(api, User32Case::GlobalClassLookup));
    }
    Ok(found)
}

/// # 契約
/// - 拒む: W で登録したクラス、NULL のモジュール (システムのクラスを問う)、ゲストのクラスに無い今在る RichEdit のクラスの名前、SetClassLongA で替えたアイコンのクラス、メニューの名前のあるクラス、256 バイトを超える名前、WNDCLASSA を書けなければ `End`。名前を読めなければ access violation
/// - 後: モジュールと名前 (大文字と小文字を区別しない) かアトムでクラスを引き、在れば WNDCLASSA (名前のポインタは問うたもの、メニューの名前の無いクラスなので NULL、クラスの追加のバイトは 0) を書いてアトムを返す。最後のエラーは変えない。無ければ WNDCLASSA を書かずに ERROR_CLASS_DOES_NOT_EXIST で 0 (guest/delphiapp.golden) @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる。クラスは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_class_info_a(ctx: &mut Ctx<'_, '_, User>, (instance, class_name, wc): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetClassInfoA";
    if instance == 0 {
        return Err(unsupported(API, User32Case::NullModuleSystemClass));
    }
    let found = match name(ctx, API, class_name)? {
        Ok(Ok(text)) => {
            let key = class_key(&text);
            module_class(ctx, API, &key, instance)?
        }
        Ok(Err(atom)) => ctx.dll().classes.get(&atom).filter(|class| class.instance == instance).map(|class| class.atom),
        Err(reply) => return Ok(reply),
    };
    let Some(class) = found.and_then(|atom| ctx.dll().classes.get(&atom)) else {
        return ctx.fail(WinError::CLASS_DOES_NOT_EXIST, 0);
    };
    require_encoding(API, Encoding::Ansi, class.encoding)?;
    if class.icon_replaced {
        return Err(unsupported(API, User32Case::ClassIconReplaced));
    }
    if class.menu_name.is_some() {
        return Err(unsupported(API, User32Case::ClassMenuNameInfo));
    }
    let fields = [class.style, class.proc_addr, 0, class.window_extra, class.instance, class.icon, class.cursor, class.background, 0, class_name];
    let atom = class.atom;
    let bytes: Vec<u8> = crate::guest::le_bytes(&fields);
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
    crate::guest::le_bytes(&[param, instance, menu, parent, cy, cx, y, x, style, name, class, ex_style])
}

/// # 契約
/// - 拒む: [`create_window_ex`] の拒むもの
/// - 後: [`create_window_ex`] の A 版 @test(sake::guests createerr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create_window_ex`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 12]) -> Result<Reply, End>)]
fn create_window_ex_a(ctx: &mut Ctx<'_, '_, User>, args: [u32; 12]) -> Result<Reply, End> {
    create_window_ex(ctx, Encoding::Ansi, args)
}

/// # 契約
/// - 拒む: [`create_window_ex`] の拒むもの
/// - 後: [`create_window_ex`] の W 版 @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create_window_ex`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 12]) -> Result<Reply, End>)]
fn create_window_ex_w(ctx: &mut Ctx<'_, '_, User>, args: [u32; 12]) -> Result<Reply, End> {
    create_window_ex(ctx, Encoding::Wide, args)
}

/// # 契約
/// - 拒む: 関数と文字種の違うクラス、ASCII でない W 版のクラスの名前、W 版の Static、[`super::frame::placement`] の拒む様式・位置・大きさ、[`entry_error`] の拒むもの、親・持ち主 (重なるウィンドウのデスクトップは除く。ダイアログの子の RichEdit は [`super::richedit::create_child`] が作る)、ゲストのクラスに無い今在る RichEdit のクラスの名前、メニューでないハンドル・他のウィンドウのメニュー、[`super::menu::resource::load_class_menu`] の拒むクラスのメニュー、他のウィンドウのあるスレッドのモジュールに無いクラスのメニュー、システムのウィンドウクラス、256 バイトを超える名前なら `End`。ウィンドウの番号が尽きれば `Limit`。読めなければ access violation
/// - 後: デスクトップを親にした重なるウィンドウは親の無いウィンドウになる (CREATESTRUCT の親は渡したまま。guest/widewin.golden)。クラスが無ければ ERROR_CANNOT_FIND_WND_CLASS で 0。他はクラスのウィンドウの数を足し、(メニューを渡さずクラスにメニューの名前があれば、モジュールに在るそのメニューを新しく作って持たせ、無ければメニューを持たせず、) 作成の途中のウィンドウを登録して、[`entry_error`] の最後のエラーを書き、重なるウィンドウには WM_GETMINMAXINFO、ポップアップには WM_NCCREATE を送る @test(sake::guests createerr::the_default_host_matches_windows) @test(sake::guests classmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — クラスのメニューを作った後か、クラスのウィンドウの数を足した後で、ウィンドウの番号が尽きるか、最後のエラーを書くか、手続きが無いと分かって止まる
/// - 順序: クラスの数を足してからウィンドウを登録し、その後で最初のメッセージを送る
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, [u32; 12]) -> Result<Reply, End>)]
fn create_window_ex(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, args: [u32; 12]) -> Result<Reply, End> {
    let at = ctx.at();
    let api = encoding.create_window();
    let [ex_style, class_name, title, style, x, y, cx, cy, parent, menu, instance, _param] = args;
    if parent != 0 && !(parent == desktop::DESKTOP && style & (super::frame::WS_POPUP | WS_CHILD) == 0) {
        // ダイアログの子に作る RichEdit (riched32 を読み込んだ後の、ゲストのクラスに無い RichEdit の名前)。
        let rich = match class::class_name(ctx, api, encoding, class_name)? {
            Ok(Ok(text)) => {
                let key = class_key(&text);
                if ctx.dll().find_class(&key, instance).is_some() { None } else { super::richedit::present(ctx, &key) }
            }
            Ok(Err(_)) => None,
            Err(reply) => return Ok(reply),
        };
        return match rich {
            Some(class) => super::richedit::create_child(ctx, args, class),
            None => Err(unsupported(api, User32Case::ParentOrOwner)),
        };
    }
    let placement = super::frame::placement(api, style, ex_style, [x, y, cx, cy])?;
    if menu != 0 {
        if ctx.dll().menus.get(menu).is_none() {
            return Err(unsupported(api, User32Case::NotMenuMenuHandle));
        }
        if ctx.dll().windows.values().any(|window| window.menu.as_ref().is_some_and(|placed| placed.handle == menu)) {
            return Err(unsupported(api, User32Case::OtherWindowMenu));
        }
    }
    let atom = match class::class_name(ctx, api, encoding, class_name)? {
        Ok(Ok(text)) => {
            let key = class_key(&text);
            if encoding == Encoding::Ansi && key.as_slice() == b"STATIC" && parent == 0 && menu == 0 {
                return super::control::create_top_static(ctx, placement, style, ex_style, title, instance);
            }
            if SYSTEM_CLASSES.contains(&key.as_slice()) {
                return Err(unsupported(api, User32Case::SystemClass));
            }
            module_class(ctx, api, &key, instance)?
        }
        Ok(Err(atom)) if atom < super::FIRST_ATOM => return Err(unsupported(api, User32Case::SystemClass)),
        Ok(Err(atom)) => ctx.dll().classes.get(&atom).map(|class| class.atom),
        Err(reply) => return Ok(reply),
    };
    let Some(class) = atom.and_then(|atom| ctx.dll().classes.get(&atom)) else {
        return ctx.fail(WinError::CANNOT_FIND_WND_CLASS, 0);
    };
    require_encoding(api, encoding, class.encoding)?;
    let icon = class.icon;
    let class_menu = if menu == 0 { class.menu_name.clone().map(|key| (class.instance, key)) } else { None };
    let entry_error = entry_error(ctx, api, icon, placement.overlapped)?;
    // メニューを渡さなければ、クラスのモジュールのクラスのメニューを読んで持つ (重なるウィンドウもポップアップも。
    // Windows 実機 guest/classmenu.golden)。
    // モジュールに無いクラスのメニューはメニューの無いウィンドウにする (Windows 実機 guest/classnomenu.golden)。その後の最後のエラーは、
    // スレッドの最初のウィンドウの WM_NCCREATE の後の 0 で測った。他のウィンドウのあるスレッドは測っていない。
    let menu = match class_menu {
        Some((module, name)) => match super::menu::resource::load_class_menu(ctx, api, module, &name)? {
            Some(handle) => handle,
            None if ctx.dll().windows.values().any(|window| window.thread == at.thread) => return Err(unsupported(api, User32Case::MissingClassMenuWithWindows)),
            None => 0,
        },
        None => menu,
    };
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
        text: crate::text::Wide::default(),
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
        caption_icons_asked: false,
        props: Vec::new(),
        menu: (menu != 0).then(|| super::menu::WindowMenu { handle: menu, items: Vec::new() }),
        big_icon: 0,
        system_menu: None,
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
    if placement.min_max {
        let insets = super::frame::insets(api, placement.style, placement.ex_style, false)?;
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
    let api = ctx.dll().encoding(hwnd).ok_or(state("作成の途中のウィンドウが無い"))?.create_window();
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
                return Err(unsupported(api, User32Case::CreateRefused));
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
                return Err(unsupported(api, User32Case::CreateRefused));
            }
            if window.size_pending {
                return created_window(ctx, thread, hwnd);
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
        CreateStep::Move => created_window(ctx, thread, hwnd),
    }
}

/// 作成を終える: ウィンドウを生かし、作成の引数を忘れてハンドルを返す。題名の欄のある親の無いウィンドウには、DWM の
/// WM_DWMNCRENDERINGCHANGED (1) を作ったスレッドへ投函する (Windows 実機 guest/movewin.golden: 隠れたままでも作った直後に
/// 取り出せる)。
///
/// # 契約
/// - 拒む: 投函の kome の失敗なら `End`
/// - 後: ウィンドウがあれば生かし、作成の引数を忘れ、題名の欄のある親の無いウィンドウなら WM_DWMNCRENDERINGCHANGED を投函して、ハンドルを返す答え @test(the_frame_scenario_translated_matches_windows) @test(sake::guests movewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ウィンドウを生かした後で投函の途中で止まる
pub(super) fn created_window(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Reply, End> {
    let mut rendered = false;
    if let Some(window) = ctx.dll_mut().windows.get_mut(&hwnd) {
        window.life = Life::Alive;
        rendered = window.style & super::frame::WS_CAPTION == super::frame::WS_CAPTION && super::family::parent_word(window.family) == 0;
    }
    ctx.dll_mut().creating.remove(&hwnd);
    if rendered {
        let time = super::TickCount::at(ctx.now());
        let pt = ctx.dll().desktop.cursor;
        let (user, core, env) = ctx.parts();
        super::msg::post(user, core.process, env, thread, super::Message { hwnd: hwnd.0, message: super::defproc::WM_DWMNCRENDERINGCHANGED, wparam: 1, lparam: 0, time, pt })?;
    }
    Ok(Reply::Return(hwnd.0))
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
        Then::Destroy { hwnd, step, done } => super::destroy::destroy_step(&mut Ctx::new(win, env, at), thread, hwnd, step, done),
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

/// GetWindowLong・SetWindowLong の番号 `index` を、文字種 `encoding` の関数がそのまま扱えるか確かめる。
///
/// # 契約
/// - 拒む: GWL_WNDPROC で、ウィンドウの文字種が `encoding` と違えば `Unsupported`
/// - 後: 他の番号か、無いウィンドウか、文字種の同じウィンドウなら `Ok(())` @test(sake::guests widewin::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Ctx<User>, &str, Encoding, Hwnd, u32) -> Result<(), End>)]
fn require_same_proc(ctx: &Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, hwnd: Hwnd, index: u32) -> Result<(), End> {
    match ctx.dll().encoding(hwnd) {
        Some(own) if own != encoding && index == GWL_WNDPROC => Err(unsupported(api, User32Case::OtherEncodingProc)),
        Some(_) | None => Ok(()),
    }
}

/// # 契約
/// - 拒む: [`get_window_long`] の拒むもの
/// - 後: [`get_window_long`] の A 版 @test(sake::guests desktopwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get_window_long`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_window_long_a(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32)) -> Result<Reply, End> {
    get_window_long(ctx, "GetWindowLongA", Encoding::Ansi, args)
}

/// # 契約
/// - 拒む: [`get_window_long`] の拒むもの
/// - 後: [`get_window_long`] の W 版 @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get_window_long`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_window_long_w(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32)) -> Result<Reply, End> {
    get_window_long(ctx, "GetWindowLongW", Encoding::Wide, args)
}

/// # 契約
/// - 拒む: ウィンドウと文字種の違う関数の GWL_WNDPROC (手続きの変換を測っていない)、最後のエラーを書けないか、コントロールの追加のバイトなら `End`。デスクトップの GWL_STYLE・GWL_EXSTYLE の他の番号 (Windows で測っていない) は `Unsupported`
/// - 後: 手続き・モジュール・様式・拡張の様式・利用者の値、子の親と番号 (親の無いウィンドウは 0)、0 以上の位置は追加のバイトの語。デスクトップは [`desktop::desktop_long`] @test(sake::guests desktopwin::the_default_host_matches_windows) @test(sake::guests dialog::the_default_host_matches_windows)。無いウィンドウか範囲の外なら最後のエラーを付けて 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, (u32, u32)) -> Result<Reply, End>)]
fn get_window_long(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, (hwnd, index): (u32, u32)) -> Result<Reply, End> {
    if hwnd == desktop::DESKTOP {
        return desktop::desktop_long(index).map(Reply::Return).ok_or(unsupported(api, User32Case::UnmeasuredDesktopLong));
    }
    require_same_proc(ctx, api, encoding, Hwnd(hwnd), index)?;
    let window = match window_or_fail(ctx, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    let value = match index {
        GWL_WNDPROC => window.proc_addr,
        GWL_HINSTANCE => window.instance,
        GWL_HWNDPARENT => super::family::parent_word(window.family),
        GWL_ID => super::family::id_word(window.family),
        GWL_STYLE => window.style,
        GWL_EXSTYLE => window.ex_style,
        GWL_USERDATA => window.user_data,
        _ if control_extra_bytes(index, matches!(window.role, super::Role::Control(_))) => return Err(unsupported(api, User32Case::ControlExtraBytes)),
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
/// - 拒む: [`set_window_long`] の拒むもの
/// - 後: [`set_window_long`] の A 版 @test(sake::guests ovlstatic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set_window_long`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn set_window_long_a(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32)) -> Result<Reply, End> {
    set_window_long(ctx, "SetWindowLongA", Encoding::Ansi, args)
}

/// # 契約
/// - 拒む: [`set_window_long`] の拒むもの
/// - 後: [`set_window_long`] の W 版 @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set_window_long`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn set_window_long_w(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32)) -> Result<Reply, End> {
    set_window_long(ctx, "SetWindowLongW", Encoding::Wide, args)
}

/// # 契約
/// - 拒む: ウィンドウと文字種の違う関数の GWL_WNDPROC (手続きの変換を測っていない)、今と違う様式、拡張の様式・モジュール・親・番号・コントロールの追加のバイトの書き換えなら `End`
/// - 後: 手続き・利用者の値・追加のバイトの語を `value` に替え、前の値を返す。今と同じ様式は WM_STYLECHANGING と WM_STYLECHANGED を送って前の値を返す。無いウィンドウか範囲の外なら最後のエラーを付けて 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書くか様式の列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, (u32, u32, u32)) -> Result<Reply, End>)]
fn set_window_long(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, (hwnd, index, value): (u32, u32, u32)) -> Result<Reply, End> {
    if let Err(reply) = window_or_fail(ctx, hwnd, 0)? {
        return Ok(reply);
    }
    require_same_proc(ctx, api, encoding, Hwnd(hwnd), index)?;
    let window = ctx.dll_mut().windows.get_mut(&Hwnd(hwnd)).ok_or(state("ウィンドウが無い"))?;
    let old = match index {
        GWL_WNDPROC => core::mem::replace(&mut window.proc_addr, value),
        GWL_USERDATA => core::mem::replace(&mut window.user_data, value),
        GWL_STYLE => return super::place::set_style(ctx, api, Hwnd(hwnd), value),
        GWL_HINSTANCE | GWL_HWNDPARENT | GWL_ID | GWL_EXSTYLE => {
            return Err(unsupported(api, User32Case::RewriteStyleModuleParentId));
        }
        _ if control_extra_bytes(index, matches!(window.role, super::Role::Control(_))) => return Err(unsupported(api, User32Case::ControlExtraBytes)),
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
