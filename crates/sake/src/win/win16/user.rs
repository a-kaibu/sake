//! USER の関数。

use super::gate::{Api16, Arg, AfterFlat, Call, Call16, Flat, Handler16, Procedure, ProcedureKind, Reply16, Returned};
use sake_win16::layout::{self, PAINT, POINT, RECT};
use sake_win16::message::{Thin, Wide};

use super::layout::{narrowed_to, put16};
use super::message::{self, unshaped};
use super::thunk::{Dc, Outcome, Param, signed};
use super::outside;
use crate::end::End;
use crate::guest::Va;
use crate::win::api::Dll::{self, Gdi32, Kernel32, User32};
use crate::win::api::unsupported;
use crate::win::cases::Win16Case;
use crate::win::env::abi::{self, Guest};
use crate::win::printf::{Argument, arguments};
use crate::win::{Env, GateTarget, Windows, state};

use Param::{Far, Handle, In, InOut, Instance, Int, Long, Out, Point, Resource, Word};

/// 引数の幅だけを変えて user32 の `to` を呼ぶ行。
const fn thunk(name: &'static str, params: &'static [Param], to: &'static str, answer: Outcome) -> Api16 {
    from(User32, name, params, to, answer)
}

/// 引数の幅だけを変えて `dll` の `to` を呼ぶ行。
const fn from(dll: Dll, name: &'static str, params: &'static [Param], to: &'static str, answer: Outcome) -> Api16 {
    Api16 { module: "USER", name, params, call: Call::Thunk { dll, name: to, answer } }
}

/// `$call` が処理する USER の行。
macro_rules! own {
    ($name:literal, $params:expr, $call:expr) => {
        Api16 { module: "USER", name: $name, params: $params, call: Call::Own(Handler16($call)) }
    };
}

/// 関数の表。
pub(super) static USER: &[Api16] = &[
    own!("INITAPP", &[Word], |_, _, _| Ok(Reply16::Return(1))),
    own!("GETWINDOWLONG", &[Handle, Word], super::window::get_window_long),
    own!("SETWINDOWLONG", &[Handle, Word, Long], super::window::set_window_long),
    own!("GETWINDOWWORD", &[Handle, Word], super::window::get_window_word),
    thunk("SETWINDOWWORD", &[Handle, Int, Word], "SetWindowWord", Outcome::Plain),
    own!("SENDMESSAGE", &[Handle, Word, Word, Long], super::window::send_message),
    own!("SENDDLGITEMMESSAGE", &[Handle, Int, Word, Word, Long], super::window::send_dlg_item_message),
    own!("POSTMESSAGE", &[Handle, Word, Word, Long], super::window::post_message),
    own!("CALLWINDOWPROC", &[Long, Handle, Word, Word, Long], super::window::call_window_proc),
    thunk("POSTQUITMESSAGE", &[Int], "PostQuitMessage", Outcome::Plain),
    from(Kernel32, "GETTICKCOUNT", &[], "GetTickCount", Outcome::Plain),
    thunk("SETFOCUS", &[Handle], "SetFocus", Outcome::Handle),
    thunk("ISICONIC", &[Handle], "IsIconic", Outcome::Plain),
    thunk("OPENICON", &[Handle], "OpenIcon", Outcome::Plain),
    thunk("GETCLIENTRECT", &[Handle, Out(RECT)], "GetClientRect", Outcome::Plain),
    thunk("SETWINDOWTEXT", &[Handle, Far], "SetWindowTextA", Outcome::Plain),
    thunk("BEGINPAINT", &[Handle, Out(PAINT)], "BeginPaint", Outcome::Handle),
    thunk("ENDPAINT", &[Handle, In(PAINT)], "EndPaint", Outcome::Releases(Dc::Painted(1))),
    own!("CREATEWINDOW", &[Long, Long, Long, Int, Int, Int, Int, Word, Word, Instance, Long], create_window),
    thunk("SHOWWINDOW", &[Handle, Int], "ShowWindow", Outcome::Plain),
    thunk("FINDWINDOW", &[Resource, Far], "FindWindowA", Outcome::Handle),
    thunk("DESTROYWINDOW", &[Handle], "DestroyWindow", Outcome::Frees(0)),
    thunk("MOVEWINDOW", &[Handle, Int, Int, Int, Int, Int], "MoveWindow", Outcome::Plain),
    own!("REGISTERCLASS", &[Long], register_class),
    own!("DIALOGBOX", &[Word, Long, Word, Long], dialog_box),
    own!("CREATEDIALOG", &[Word, Long, Word, Long], create_dialog),
    thunk("GETDC", &[Handle], "GetDC", Outcome::Handle),
    thunk("RELEASEDC", &[Handle, Handle], "ReleaseDC", Outcome::Releases(Dc::Argument(1))),
    thunk("GETWINDOWDC", &[Handle], "GetWindowDC", Outcome::Handle),
    thunk("FILLRECT", &[Handle, In(RECT), Handle], "FillRect", Outcome::Plain),
    thunk("FRAMERECT", &[Handle, In(RECT), Handle], "FrameRect", Outcome::Plain),
    own!("DEFWINDOWPROC", &[Word, Word, Word, Long], def_window_proc),
    own!("GETMESSAGE", &[Long, Handle, Word, Word], |win, env, call| take_message(win, env, call, "GetMessageA")),
    own!("PEEKMESSAGE", &[Long, Handle, Word, Word, Word], |win, env, call| take_message(win, env, call, "PeekMessageA")),
    own!("TRANSLATEMESSAGE", &[Long], |win, env, call| pass_message(win, env, call, "TranslateMessage")),
    own!("DISPATCHMESSAGE", &[Long], |win, env, call| pass_message(win, env, call, "DispatchMessageA")),
    thunk("UPDATEWINDOW", &[Handle], "UpdateWindow", Outcome::Plain),
    thunk("INVALIDATERECT", &[Handle, In(RECT), Int], "InvalidateRect", Outcome::Plain),
    thunk("LOADCURSOR", &[Instance, Resource], "LoadCursorA", Outcome::Handle),
    thunk("LOADICON", &[Instance, Resource], "LoadIconA", Outcome::Handle),
    thunk("LOADBITMAP", &[Instance, Resource], "LoadBitmapA", Outcome::Handle),
    thunk("LOADSTRING", &[Instance, Word, Far, Int], "LoadStringA", Outcome::Plain),
    thunk("SETWINDOWPOS", &[Handle, Handle, Int, Int, Int, Int, Word], "SetWindowPos", Outcome::Plain),
    thunk("MESSAGEBOX", &[Handle, Far, Far, Word], "MessageBoxA", Outcome::Plain),
    own!("_WSPRINTF", &[], wsprintf),
    from(Gdi32, "SELECTPALETTE", &[Handle, Handle, Int], "SelectPalette", Outcome::Handle),
    from(Gdi32, "REALIZEPALETTE", &[Handle], "RealizePalette", Outcome::Plain),
    thunk("GETSYSTEMMETRICS", &[Int], "GetSystemMetrics", Outcome::Plain),
    thunk("GETSYSCOLOR", &[Int], "GetSysColor", Outcome::Plain),
    thunk("GETASYNCKEYSTATE", &[Int], "GetAsyncKeyState", Outcome::Plain),
    thunk("ISZOOMED", &[Handle], "IsZoomed", Outcome::Plain),
    thunk("GETWINDOWRECT", &[Handle, Out(RECT)], "GetWindowRect", Outcome::Plain),
    thunk("KILLTIMER", &[Handle, Word], "KillTimer", Outcome::Plain),
    own!("SETTIMER", &[Handle, Word, Word, Long], set_timer),
    thunk("GETKEYSTATE", &[Int], "GetKeyState", Outcome::Plain),
    thunk("GETSUBMENU", &[Handle, Int], "GetSubMenu", Outcome::Handle),
    thunk("DRAWMENUBAR", &[Handle], "DrawMenuBar", Outcome::Plain),
    thunk("CHECKMENUITEM", &[Handle, Word, Word], "CheckMenuItem", Outcome::Plain),
    thunk("ENABLEMENUITEM", &[Handle, Word, Word], "EnableMenuItem", Outcome::Plain),
    thunk("SETMENU", &[Handle, Handle], "SetMenu", Outcome::Plain),
    thunk("LOADMENU", &[Instance, Resource], "LoadMenuA", Outcome::Handle),
    thunk("GETCURSORPOS", &[Out(POINT)], "GetCursorPos", Outcome::Plain),
    thunk("SETCURSORPOS", &[Int, Int], "SetCursorPos", Outcome::Plain),
    thunk("SETCURSOR", &[Handle], "SetCursor", Outcome::Handle),
    thunk("SHOWCURSOR", &[Int], "ShowCursor", Outcome::Plain),
    thunk("SETCAPTURE", &[Handle], "SetCapture", Outcome::Handle),
    thunk("RELEASECAPTURE", &[], "ReleaseCapture", Outcome::Plain),
    thunk("GETCAPTURE", &[], "GetCapture", Outcome::Handle),
    thunk("GETTOPWINDOW", &[Handle], "GetTopWindow", Outcome::Handle),
    thunk("GETACTIVEWINDOW", &[], "GetActiveWindow", Outcome::Handle),
    thunk("BRINGWINDOWTOTOP", &[Handle], "BringWindowToTop", Outcome::Plain),
    thunk("ISWINDOW", &[Handle], "IsWindow", Outcome::Plain),
    thunk("ENABLEWINDOW", &[Handle, Int], "EnableWindow", Outcome::Plain),
    thunk("ISWINDOWENABLED", &[Handle], "IsWindowEnabled", Outcome::Plain),
    thunk("GETWINDOWTEXT", &[Handle, Far, Int], "GetWindowTextA", Outcome::Plain),
    thunk("GETDLGCTRLID", &[Handle], "GetDlgCtrlID", Outcome::Plain),
    thunk("CLIENTTOSCREEN", &[Handle, InOut(POINT)], "ClientToScreen", Outcome::Plain),
    thunk("SCREENTOCLIENT", &[Handle, InOut(POINT)], "ScreenToClient", Outcome::Plain),
    thunk("SCROLLWINDOW", &[Handle, Int, Int, In(RECT), In(RECT)], "ScrollWindow", Outcome::Plain),
    thunk("SETSCROLLPOS", &[Handle, Int, Int, Int], "SetScrollPos", Outcome::Plain),
    thunk("SETSCROLLRANGE", &[Handle, Int, Int, Int, Int], "SetScrollRange", Outcome::Plain),
    thunk("SETRECT", &[Out(RECT), Int, Int, Int, Int], "SetRect", Outcome::Plain),
    thunk("OFFSETRECT", &[InOut(RECT), Int, Int], "OffsetRect", Outcome::Plain),
    thunk("INTERSECTRECT", &[Out(RECT), In(RECT), In(RECT)], "IntersectRect", Outcome::Plain),
    thunk("PTINRECT", &[In(RECT), Point], "PtInRect", Outcome::Plain),
    thunk("DRAWTEXT", &[Handle, Far, Int, InOut(RECT), Word], "DrawTextA", Outcome::Plain),
    thunk("GETDLGITEM", &[Handle, Int], "GetDlgItem", Outcome::Handle),
    thunk("SETDLGITEMTEXT", &[Handle, Int, Far], "SetDlgItemTextA", Outcome::Plain),
    thunk("GETDLGITEMTEXT", &[Handle, Int, Far, Int], "GetDlgItemTextA", Outcome::Plain),
    thunk("CHECKRADIOBUTTON", &[Handle, Int, Int, Int], "CheckRadioButton", Outcome::Plain),
    thunk("CHECKDLGBUTTON", &[Handle, Int, Word], "CheckDlgButton", Outcome::Plain),
    thunk("ENDDIALOG", &[Handle, Int], "EndDialog", Outcome::Plain),
    thunk("DESTROYICON", &[Handle], "DestroyIcon", Outcome::Frees(0)),
    from(Kernel32, "GETCURRENTTIME", &[], "GetTickCount", Outcome::Plain),
    thunk("CREATEMENU", &[], "CreateMenu", Outcome::Handle),
    thunk("CREATEPOPUPMENU", &[], "CreatePopupMenu", Outcome::Handle),
    thunk("DESTROYMENU", &[Handle], "DestroyMenu", Outcome::Frees(0)),
    thunk("GETMENU", &[Handle], "GetMenu", Outcome::Handle),
    thunk("GETSYSTEMMENU", &[Handle, Int], "GetSystemMenu", Outcome::Handle),
    thunk("GETMENUITEMCOUNT", &[Handle], "GetMenuItemCount", Outcome::Plain),
    thunk("GETMENUITEMID", &[Handle, Int], "GetMenuItemID", Outcome::Plain),
    thunk("DELETEMENU", &[Handle, Word, Word], "DeleteMenu", Outcome::Plain),
    thunk("REMOVEMENU", &[Handle, Word, Word], "RemoveMenu", Outcome::Plain),
    own!("APPENDMENU", &[Handle, Word, Word, Long], append_menu),
    own!("INSERTMENU", &[Handle, Word, Word, Word, Long], |win, env, call| at_menu(win, env, call, "InsertMenuA")),
    own!("MODIFYMENU", &[Handle, Word, Word, Word, Long], |win, env, call| at_menu(win, env, call, "ModifyMenuA")),
    own!("CHANGEMENU", &[Handle, Word, Long, Word, Word], change_menu),
];

/// 項目が別のメニューを開く (MF_POPUP)。
const MF_POPUP: u32 = 0x10;
/// 項目がビットマップ (MF_BITMAP)。
const MF_BITMAP: u32 = 0x4;
/// 項目が区切り (MF_SEPARATOR)。
const MF_SEPARATOR: u32 = 0x800;
/// 項目をプログラムが描く (MF_OWNERDRAW)。ChangeMenu では同じビットが末尾へ足す (MF_APPEND)。
const MF_OWNERDRAW: u32 = 0x100;
/// ChangeMenu の操作: 指す項目を変える・末尾へ足す・消す・外す。どれも無ければ指す項目の前へ入れる。
const MF_CHANGE: u32 = 0x80;
const MF_APPEND: u32 = 0x100;
const MF_DELETE: u32 = 0x200;
const MF_REMOVE: u32 = 0x1000;

/// 項目の番号と中身を 32 ビットの値にする。番号は MF_POPUP ならメニューのハンドル。中身はビットマップならハンドル、区切りと
/// 自分で描く項目なら積んだ値、他は文字列の番地。
///
/// # 契約
/// - 拒む: 文字列の指す所が無ければ `End`
/// - 後: 番号と中身 @test(sake::win16gui menus_are_built_with_narrow_values)
/// - 変える: なし
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&Windows, u32, u32, u32) -> Result<(u32, u32), End>)]
fn menu_item(win: &Windows, flags: u32, id: u32, item: u32) -> Result<(u32, u32), End> {
    let id = if flags & MF_POPUP == 0 { id } else { win.wide_handle(id) };
    let item = if flags & MF_BITMAP != 0 {
        win.wide_handle(item)
    } else if flags & (MF_SEPARATOR | MF_OWNERDRAW) != 0 {
        item
    } else {
        win.far(item)?
    };
    Ok((id, item))
}

/// user32 の `name` を `args` で呼び、答えをそのまま返す。
fn menu_call(name: &'static str, args: &[u32]) -> Reply16 {
    Reply16::Flat(Flat { dll: User32, name, args: args.iter().copied().map(Arg::Value).collect(), back: AfterFlat::Plain, keep: Vec::new() })
}

/// 末尾へ項目を足す。
///
/// # 契約
/// - 拒む: 引数の数が違うか、文字列の指す所が無ければ `End`
/// - 後: AppendMenuA の答え @test(sake::win16gui menus_are_built_with_narrow_values)
/// - 変える: なし
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn append_menu(win: &mut Windows, _env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [menu, flags, id, item] = call.args[..] else { return Err(state("引数の数")) };
    let (id, item) = menu_item(win, flags, id, item)?;
    Ok(menu_call("AppendMenuA", &[win.wide_handle(menu), flags, id, item]))
}

/// 指す項目の所へ入れるか、指す項目を変える。
///
/// # 契約
/// - 拒む: 引数の数が違うか、文字列の指す所が無ければ `End`
/// - 後: `name` の答え @test(sake::win16gui menus_are_built_with_narrow_values)
/// - 変える: なし
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&Windows, &mut Env, &Call16, &str) -> Result<Reply16, End>)]
fn at_menu(win: &Windows, _env: &mut Env<'_>, call: &Call16, name: &'static str) -> Result<Reply16, End> {
    let [menu, at, flags, id, item] = call.args[..] else { return Err(state("引数の数")) };
    let (id, item) = menu_item(win, flags, id, item)?;
    Ok(menu_call(name, &[win.wide_handle(menu), at, flags, id, item]))
}

/// Windows 3.0 より前からの ChangeMenu。操作のビットで今の関数のどれかになる (Windows 3.1 SDK の文書。16 ビットだけの関数で
/// 実機未確認)。
///
/// # 契約
/// - 拒む: 引数の数が違うか、文字列の指す所が無ければ `End`
/// - 後: MF_APPEND は AppendMenuA、MF_DELETE は DeleteMenu、MF_REMOVE は RemoveMenu、MF_CHANGE は ModifyMenuA、他は
///   InsertMenuA。操作のビットは除いて渡す @test(sake::win16gui menus_are_built_with_narrow_values)
/// - 変える: なし
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn change_menu(win: &mut Windows, _env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [menu, at, item, id, flags] = call.args[..] else { return Err(state("引数の数")) };
    let menu = win.wide_handle(menu);
    let rest = flags & !(MF_APPEND | MF_DELETE | MF_REMOVE | MF_CHANGE);
    if flags & MF_DELETE != 0 {
        return Ok(menu_call("DeleteMenu", &[menu, at, rest]));
    }
    if flags & MF_REMOVE != 0 {
        return Ok(menu_call("RemoveMenu", &[menu, at, rest]));
    }
    let (id, item) = menu_item(win, rest, id, item)?;
    Ok(if flags & MF_APPEND != 0 {
        menu_call("AppendMenuA", &[menu, rest, id, item])
    } else if flags & MF_CHANGE != 0 {
        menu_call("ModifyMenuA", &[menu, at, rest, id, item])
    } else {
        menu_call("InsertMenuA", &[menu, at, rest, id, item])
    })
}

/// 手続きの無いタイマー (WM_TIMER を送る) を置く。
///
/// # 契約
/// - 拒む: 引数の数が違うか、タイマーの手続きがあれば `End`
/// - 後: SetTimer の答え @test(sake::win16gui a_timer_sends_its_message_until_killed)
/// - 変える: なし
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn set_timer(win: &mut Windows, _env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [hwnd, id, elapse, procedure] = call.args[..] else { return Err(state("引数の数")) };
    if procedure != 0 {
        return Err(unsupported("SetTimer", Win16Case::TimerProcedure));
    }
    let args = [win.wide_handle(hwnd), id, elapse, 0];
    Ok(Reply16::Flat(Flat { dll: User32, name: "SetTimer", args: args.map(Arg::Value).to_vec(), back: AfterFlat::Plain, keep: Vec::new() }))
}

/// `CW_USEDEFAULT` の 16 ビットの値。
const USE_DEFAULT: u32 = 0x8000;

/// 広げた引数で CreateWindowExA を呼び、ウィンドウの番号を返す。位置と大きさの 0x8000 は CW_USEDEFAULT。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 広げた引数で CreateWindowExA を呼び、ウィンドウの番号を返す。位置と大きさの 0x8000 は CW_USEDEFAULT @test(sake::win16gui a_window_procedure_sees_narrow_messages)
/// - 変える: win
/// - 失敗: 変えうる win — 途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn create_window(win: &mut Windows, _env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [class, title, style, x, y, width, height, parent, menu, instance, param] = call.args[..] else { return Err(state("引数の数")) };
    let place = |value: u32| if value & 0xFFFF == USE_DEFAULT { 0x8000_0000 } else { signed(value) };
    // 子のウィンドウの menu は番号。
    let menu = if style & 0xC000_0000 == 0x4000_0000 { menu } else { win.wide_handle(menu) };
    let instance = if instance == 0 { 0 } else { win.core.image_base };
    let args = [0, win.resource_name(class)?, win.far(title)?, style, place(x), place(y), place(width), place(height), win.wide_handle(parent), menu, instance, param];
    Ok(Reply16::Flat(Flat { dll: User32, name: "CreateWindowExA", args: args.map(Arg::Value).to_vec(), back: AfterFlat::Window, keep: Vec::new() }))
}

/// `far` からの N バイト。
///
/// # 契約
/// - 拒む: 指す所が無いか読めなければ `End`
/// - 後: `far` からの N バイト @test(sake::win16gui a_window_procedure_sees_narrow_messages)
/// - 変える: env
/// - 失敗: 変えうる env — 読む途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&Windows, &mut Env, u32) -> Result<[u8; N], End>)]
fn record<const N: usize>(win: &Windows, env: &mut Env<'_>, far: u32) -> Result<[u8; N], End> {
    let at = Va::new(win.far(far)?);
    let mut bytes = [0; N];
    abi::read_into(win.core.process, env, at, &mut bytes).or_fault()?.map_err(|_| outside())?;
    Ok(bytes)
}

/// ダイアログの手続きを登録して、`name` を呼ぶ。
///
/// # 契約
/// - 拒む: [`dialog_box`] の拒むもの
/// - 後: `name` を呼ぶ返事 @test(sake::win16gui a_dialog_box_runs_its_procedure)
/// - 変える: win
/// - 失敗: 変えうる win — 入口を作った後で止まる
fn dialog_box_of(win: &mut Windows, name: &'static str, call: &Call16) -> Result<Reply16, End> {
    let [instance, template, owner, far] = call.args[..] else { return Err(state("引数の数")) };
    let procedure = win.gate_address(GateTarget::Procedure(Procedure { kind: ProcedureKind::Dialog, far })).ok_or(state("手続きの入口"))?;
    let instance = if instance == 0 { 0 } else { win.core.image_base };
    let values = [instance, win.resource_name(template)?, win.wide_handle(owner), procedure, 0];
    Ok(Reply16::Flat(Flat { dll: User32, name, args: values.map(Arg::Value).to_vec(), back: AfterFlat::Plain, keep: Vec::new() }))
}

/// ダイアログの雛形の資源から、終わるまで戻らないダイアログを出す (DialogBoxParamA の引数 0)。
///
/// # 契約
/// - 拒む: 引数の数が違うか、資源の名前が読めないか、入口が尽きたら `End`
/// - 後: 手続きの入口を渡して DialogBoxParamA を呼ぶ @test(sake::win16gui a_dialog_box_runs_its_procedure)
/// - 変える: win
/// - 失敗: 変えうる win — 入口を作った後で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn dialog_box(win: &mut Windows, _env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    dialog_box_of(win, "DialogBoxParamA", call)
}

/// ダイアログの雛形の資源から、ウィンドウを返すダイアログを作る (CreateDialogParamA の引数 0)。
///
/// # 契約
/// - 拒む: 引数の数が違うか、資源の名前が読めないか、入口が尽きたら `End`
/// - 後: 手続きの入口を渡して CreateDialogParamA を呼ぶ @test(sake::win16gui a_dialog_box_runs_its_procedure)
/// - 変える: win
/// - 失敗: 変えうる win — 入口を作った後で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn create_dialog(win: &mut Windows, _env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    dialog_box_of(win, "CreateDialogParamA", call)
}

/// 手続きを 32 ビットの側から呼べる入口にして RegisterClassA を呼ぶ。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 手続きを 32 ビットの側から呼べる入口にして RegisterClassA を呼ぶ @test(sake::win16gui a_window_procedure_sees_narrow_messages)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn register_class(win: &mut Windows, env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [far] = call.args[..] else { return Err(state("引数の数")) };
    let bytes: [u8; 26] = record(win, env, far)?;
    let word = |at: usize| bytes.get(at..at.saturating_add(2)).and_then(|word| word.try_into().ok()).map(u16::from_le_bytes).map(u32::from).ok_or(state("WNDCLASS"));
    let long = |at: usize| Ok::<u32, End>(word(at)? | word(at.saturating_add(2))? << 16);
    let procedure = win.gate_address(GateTarget::Procedure(Procedure { kind: ProcedureKind::Window, far: long(2)? })).ok_or(state("手続きの入口"))?;
    // 背景は、システムの色の番号に 1 を足した値か、ブラシ。
    let brush = win.wide_handle(word(16)?);
    let instance = if word(10)? == 0 { 0 } else { win.core.image_base };
    let fields = [word(0)?, procedure, word(6)?, word(8)?, instance, win.wide_handle(word(12)?), win.wide_handle(word(14)?), brush, win.resource_name(long(18)?)?, win.resource_name(long(22)?)?];
    let wide: Vec<u8> = fields.iter().flat_map(|field| field.to_le_bytes()).collect();
    Ok(Reply16::Flat(Flat { dll: User32, name: "RegisterClassA", args: vec![Arg::Bytes(wide)], back: AfterFlat::Plain, keep: Vec::new() }))
}

/// 広げた引数で DefWindowProcA を呼び、書かれた構造体を書き戻す。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 広げた引数で DefWindowProcA を呼び、書かれた構造体を書き戻す @test(sake::win16gui a_window_procedure_sees_narrow_messages)
/// - 変える: env
/// - 失敗: 変えうる env — 途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn def_window_proc(win: &mut Windows, env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [hwnd, number, word, far] = call.args[..] else { return Err(state("引数の数")) };
    let head = vec![Arg::Value(win.wide_handle(hwnd))];
    Ok(Reply16::Flat(super::window::carried(win, env, "DefWindowProcA", head, [number, word, far])?))
}

/// 既定の手続きが写しに書いた構造体を、16 ビットの側へ書く。
///
/// # 契約
/// - 拒む: 写しを読めないか、書き戻せなければ `End`
/// - 後: 構造体を 16 ビットの形で書き、値はそのまま @test(sake::win16gui a_window_procedure_sees_narrow_messages)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 写す途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Returned) -> Result<u32, End>)]
pub(super) fn defaulted_back(win: &mut Windows, env: &mut Env<'_>, returned: &Returned) -> Result<u32, End> {
    let [number, word, far] = returned.keep[..] else { return Err(state("既定の手続きの書き戻し")) };
    let (Some(fields), Some(at)) = (message::written(number, word), returned.scratch.first()) else { return Err(state("既定の手続きの書き戻し")) };
    let wide = super::layout::bytes16(win, env, *at, layout::wide_len(fields))?;
    narrowed_to(win, env, far, fields, &wide)?;
    Ok(returned.value)
}

/// MSG を 16 ビットの形で書く。PeekMessage が無いと答えたら書かない。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: MSG を 16 ビットの形で書く。PeekMessage が無いと答えたら書かない @test(sake::win16gui messages_travel_through_the_queue)
/// - 変える: なし
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&Windows, &mut Env, &Call16, &str) -> Result<Reply16, End>)]
fn take_message(win: &Windows, _env: &mut Env<'_>, call: &Call16, name: &'static str) -> Result<Reply16, End> {
    let (&[far, hwnd, first, last], rest) = call.args.split_first_chunk::<4>().ok_or(state("引数の数"))?;
    let mut args = vec![Arg::Bytes(vec![0; 28]), Arg::Value(win.wide_handle(hwnd)), Arg::Value(first), Arg::Value(last)];
    args.extend(rest.iter().copied().map(Arg::Value));
    let peek = u32::from(!rest.is_empty());
    Ok(Reply16::Flat(Flat { dll: User32, name, args, back: AfterFlat::Message, keep: vec![far, peek] }))
}

/// 取り出した MSG を 16 ビットの形で書く。PeekMessage が無いと答えたら書かない。
///
/// # 契約
/// - 拒む: 写しを読めないか、書けなければ `End`
/// - 後: 取り出した MSG を 16 ビットの形で書く。PeekMessage が無いと答えたら書かない @test(sake::win16gui messages_travel_through_the_queue)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 写す途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Returned) -> Result<u32, End>)]
pub(super) fn message_back(win: &mut Windows, env: &mut Env<'_>, returned: &Returned) -> Result<u32, End> {
    let [far, peek] = returned.keep[..] else { return Err(state("MSG")) };
    if peek == 1 && returned.value == 0 { return Ok(0) }
    let at = returned.scratch.first().ok_or(state("MSG"))?;
    let mut words = [[0; 4]; 7];
    abi::read_into(win.core.process, env, *at, words.as_flattened_mut()).or_fault()?.map_err(|_| state("MSG を読めない"))?;
    let [hwnd, message, word, long, time, x, y] = words.map(u32::from_le_bytes);
    let thin = sake_win16::message::narrow(win, Wide { message, word, long }).map_err(unshaped)?;
    let hwnd = win.narrow_handle(hwnd)?;
    let half = |value: u32| layout::clamped(value).to_le_bytes();
    let narrow = [&hwnd.to_le_bytes()[..], &thin.message.to_le_bytes(), &thin.word.to_le_bytes(), &thin.long.to_le_bytes(), &time.to_le_bytes(), &half(x), &half(y)].concat();
    put16(win, env, Va::new(win.far(far)?), &narrow)?;
    Ok(returned.value)
}

/// MSG を 32 ビットの形にして `name` を呼ぶ。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: MSG を 32 ビットの形にして `name` を呼ぶ @test(sake::win16gui messages_travel_through_the_queue)
/// - 変える: env
/// - 失敗: 変えうる env — 途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&Windows, &mut Env, &Call16, &str) -> Result<Reply16, End>)]
fn pass_message(win: &Windows, env: &mut Env<'_>, call: &Call16, name: &'static str) -> Result<Reply16, End> {
    let [far] = call.args[..] else { return Err(state("引数の数")) };
    let [h0, h1, m0, m1, w0, w1, l0, l1, l2, l3, t0, t1, t2, t3, x0, x1, y0, y1]: [u8; 18] = record(win, env, far)?;
    let word = |a, b| u16::from_le_bytes([a, b]);
    let thin = Thin { message: word(m0, m1), word: word(w0, w1), long: u32::from_le_bytes([l0, l1, l2, l3]) };
    let wide = sake_win16::message::widen(win, thin).map_err(unshaped)?;
    let fields = [win.wide_handle(u32::from(word(h0, h1))), wide.message, wide.word, wide.long, u32::from_le_bytes([t0, t1, t2, t3]), signed(u32::from(word(x0, x1))), signed(u32::from(word(y0, y1)))];
    let wide = fields.iter().flat_map(|field| field.to_le_bytes()).collect();
    Ok(Reply16::Flat(Flat { dll: User32, name, args: vec![Arg::Bytes(wide)], back: AfterFlat::Plain, keep: Vec::new() }))
}

/// 引数の幅だけを変えて、並びを受け取る 32 ビットの関数に書かせる。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、後の Windows の書式か、kome の失敗なら `End`
/// - 後: 引数の幅を広げて wvsprintfA に書かせ、書いた文字の数を返す @test(sake::win16 strings_are_copied_and_formatted)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn wsprintf(win: &mut Windows, env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let mut at = call.rest;
    let mut next = |win: &Windows, env: &mut Env<'_>, len: u32| -> Result<u32, End> {
        let mut bytes = [0; 4];
        let part = bytes.get_mut(..usize::try_from(len).map_err(|_| state("引数の幅"))?).ok_or(state("引数の幅"))?;
        abi::read_into(win.core.process, env, at, part).or_fault()?.map_err(|_| outside())?;
        at = at.wrapping_add(len);
        Ok(u32::from_le_bytes(bytes))
    };
    let (to, format) = (next(win, env, 4)?, next(win, env, 4)?);
    let template = super::kernel::string16(win, env, format)?;
    let mut wide = Vec::new();
    for argument in arguments(&template).ok_or(unsupported("wsprintf", Win16Case::LaterFormat))? {
        let value = match argument {
            Argument::Signed => signed(next(win, env, 2)?),
            Argument::Unsigned => next(win, env, 2)?,
            Argument::Long => next(win, env, 4)?,
            Argument::Text => {
                let far = next(win, env, 4)?;
                win.far(far)?
            }
        };
        wide.extend_from_slice(&value.to_le_bytes());
    }
    let args = vec![Arg::Value(win.far(to)?), Arg::Value(win.far(format)?), Arg::Bytes(wide)];
    Ok(Reply16::Flat(Flat { dll: User32, name: "wvsprintfA", args, back: AfterFlat::Plain, keep: Vec::new() }))
}
