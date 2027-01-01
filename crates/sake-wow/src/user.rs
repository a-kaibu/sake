//! USER の関数。

mod format;
mod menu;
mod queue;
mod tabbed;

use format::wsprintf;
use menu::{append_menu, at_menu, change_menu};
use queue::{pass_message, take_message};
use tabbed::tabbed_text_out;
pub(crate) use queue::message_back;

use sake::end::End;
use sake::guest::Va;
use sake::win::api::Dll::{self, Gdi32, Kernel32, User32};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::win16::{Win16, needs};
use sake_win16::layout::{self, PAINT, POINT, RECT};
use sake_win16_core::records::{self, WindowClass, int};
use sake_win16_core::stack::Arg;
use sake_win16_core::system::{AfterFlat, Procedure, ProcedureKind};

use crate::gate::{Api16, Call, Call16, Flat, Handler16, Reply16, Returned};
use crate::guest;
use crate::message;
use crate::thunk::{Dc, Outcome, Param};
use crate::window;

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
pub(crate) static USER: &[Api16] = &[
    own!("INITAPP", &[Word], |_, _| Ok(Reply16::Return(1))),
    own!("GETWINDOWLONG", &[Handle, Word], window::get_window_long),
    own!("SETWINDOWLONG", &[Handle, Word, Long], window::set_window_long),
    own!("GETWINDOWWORD", &[Handle, Word], window::get_window_word),
    thunk("SETWINDOWWORD", &[Handle, Int, Word], "SetWindowWord", Outcome::Plain),
    own!("SENDMESSAGE", &[Handle, Word, Word, Long], window::send_message),
    own!("SENDDLGITEMMESSAGE", &[Handle, Int, Word, Word, Long], window::send_dlg_item_message),
    own!("POSTMESSAGE", &[Handle, Word, Word, Long], window::post_message),
    own!("CALLWINDOWPROC", &[Long, Handle, Word, Word, Long], window::call_window_proc),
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
    own!("GETMESSAGE", &[Long, Handle, Word, Word], |ctx, call| take_message(ctx, call, "GetMessageA")),
    own!("PEEKMESSAGE", &[Long, Handle, Word, Word, Word], |ctx, call| take_message(ctx, call, "PeekMessageA")),
    own!("TRANSLATEMESSAGE", &[Long], |ctx, call| pass_message(ctx, call, "TranslateMessage")),
    own!("DISPATCHMESSAGE", &[Long], |ctx, call| pass_message(ctx, call, "DispatchMessageA")),
    thunk("UPDATEWINDOW", &[Handle], "UpdateWindow", Outcome::Plain),
    thunk("INVALIDATERECT", &[Handle, In(RECT), Int], "InvalidateRect", Outcome::Plain),
    thunk("LOADCURSOR", &[Instance, Resource], "LoadCursorA", Outcome::Handle),
    thunk("LOADICON", &[Instance, Resource], "LoadIconA", Outcome::Handle),
    thunk("DRAWICON", &[Handle, Int, Int, Handle], "DrawIcon", Outcome::Plain),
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
    own!("TABBEDTEXTOUT", &[Handle, Int, Int, Far, Int, Int, Long, Int], tabbed_text_out),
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
    own!("INSERTMENU", &[Handle, Word, Word, Word, Long], |ctx, call| at_menu(ctx, call, "InsertMenuA")),
    own!("MODIFYMENU", &[Handle, Word, Word, Word, Long], |ctx, call| at_menu(ctx, call, "ModifyMenuA")),
    own!("CHANGEMENU", &[Handle, Word, Long, Word, Word], change_menu),
];

/// user32 の `name` を `args` で呼び、答えをそのまま返す。
fn user32(name: &'static str, args: &[u32], back: AfterFlat) -> Reply16 {
    Reply16::Flat(Flat { dll: User32, name, args: args.iter().copied().map(Arg::Value).collect(), back, keep: Vec::new() })
}

/// タイマーを置く。手続きがあれば、32 ビットの側から呼べる入口にして渡す。手続きの引数はウィンドウの手続きと同じ幅の並び
/// (HWND、WM_TIMER、番号、時刻)。
///
/// # 契約
/// - 拒む: 引数の数が違うか、入口が尽きれば `End`
/// - 後: SetTimer の答え @test(sake::win16gui a_timer_sends_its_message_until_killed) @test(sake::win16timer a_timer_procedure_is_called_by_dispatch)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn set_timer(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [hwnd, id, elapse, far] = call.args[..] else { return Err(state("引数の数")) };
    let procedure = window::flat_procedure(ctx, far)?;
    Ok(user32("SetTimer", &[guest::wide(ctx, hwnd)?, id, elapse, procedure], AfterFlat::Plain))
}

/// `CW_USEDEFAULT` の 16 ビットの値。
const USE_DEFAULT: u32 = 0x8000;

/// 広げた引数で CreateWindowExA を呼び、ウィンドウの番号を返す。位置と大きさの 0x8000 は CW_USEDEFAULT。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 広げた引数で CreateWindowExA を呼び、ウィンドウの番号を返す。位置と大きさの 0x8000 は CW_USEDEFAULT @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn create_window(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [class, title, style, x, y, width, height, parent, menu, instance, param] = call.args[..] else { return Err(state("引数の数")) };
    let place = |value: u32| if value & 0xFFFF == USE_DEFAULT { 0x8000_0000 } else { int(value) };
    // 子のウィンドウの menu は番号。
    let menu = if style & 0xC000_0000 == 0x4000_0000 { menu } else { guest::wide(ctx, menu)? };
    let instance = guest::instance_of(ctx, instance);
    let args = [0, guest::resource_name(ctx, class)?, guest::far(ctx, title)?, style, place(x), place(y), place(width), place(height), guest::wide(ctx, parent)?, menu, instance, param];
    Ok(user32("CreateWindowExA", &args, AfterFlat::Handle))
}

/// ダイアログの手続きを登録して、`name` を呼ぶ。
///
/// # 契約
/// - 拒む: [`dialog_box`] の拒むもの
/// - 後: `name` を呼ぶ返事 @test(sake::win16gui a_dialog_box_runs_its_procedure)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &str, &Call16) -> Result<Reply16, End>)]
fn dialog_box_of(ctx: &mut Ctx<'_, '_, Win16>, name: &'static str, call: &Call16) -> Result<Reply16, End> {
    let [instance, template, owner, far] = call.args[..] else { return Err(state("引数の数")) };
    let procedure = needs::procedure_address(ctx, Procedure { kind: ProcedureKind::Dialog, far })?;
    Ok(user32(name, &[guest::instance_of(ctx, instance), guest::resource_name(ctx, template)?, guest::wide(ctx, owner)?, procedure, 0], AfterFlat::Plain))
}

/// ダイアログの雛形の資源から、終わるまで戻らないダイアログを出す (DialogBoxParamA の引数 0)。
///
/// # 契約
/// - 拒む: 引数の数が違うか、資源の名前が読めないか、入口が尽きたら `End`
/// - 後: 手続きの入口を渡して DialogBoxParamA を呼ぶ @test(sake::win16gui a_dialog_box_runs_its_procedure)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn dialog_box(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    dialog_box_of(ctx, "DialogBoxParamA", call)
}

/// ダイアログの雛形の資源から、ウィンドウを返すダイアログを作る (CreateDialogParamA の引数 0)。
///
/// # 契約
/// - 拒む: 引数の数が違うか、資源の名前が読めないか、入口が尽きたら `End`
/// - 後: 手続きの入口を渡して CreateDialogParamA を呼ぶ @test(sake::win16gui a_dialog_box_runs_its_procedure)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn create_dialog(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    dialog_box_of(ctx, "CreateDialogParamA", call)
}

/// 手続きを 32 ビットの側から呼べる入口にして RegisterClassA を呼ぶ。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 手続きを 32 ビットの側から呼べる入口にして RegisterClassA を呼ぶ @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn register_class(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let at = Va::new(guest::far(ctx, call.only()?)?);
    let class = WindowClass::read(&guest::array(ctx, at)?);
    let procedure = needs::procedure_address(ctx, Procedure { kind: ProcedureKind::Window, far: class.procedure })?;
    let fields = [
        class.style,
        procedure,
        class.class_extra,
        class.window_extra,
        guest::instance_of(ctx, class.instance),
        guest::wide(ctx, class.icon)?,
        guest::wide(ctx, class.cursor)?,
        guest::wide(ctx, class.background)?,
        guest::resource_name(ctx, class.menu)?,
        guest::resource_name(ctx, class.name)?,
    ];
    Ok(Reply16::Flat(Flat { dll: User32, name: "RegisterClassA", args: vec![Arg::Bytes(records::bytes(&fields))], back: AfterFlat::Plain, keep: Vec::new() }))
}

/// 広げた引数で DefWindowProcA を呼び、書かれた構造体を書き戻す。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 広げた引数で DefWindowProcA を呼び、書かれた構造体を書き戻す @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn def_window_proc(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    Ok(Reply16::Flat(window::addressed(ctx, call, "DefWindowProcA")?))
}

/// 既定の手続きが写しに書いた構造体を、16 ビットの側へ書く。
///
/// # 契約
/// - 拒む: 写しを読めないか、書き戻せなければ `End`
/// - 後: 構造体を 16 ビットの形で書き、値はそのまま @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Returned) -> Result<u32, End>)]
pub(crate) fn defaulted_back(ctx: &mut Ctx<'_, '_, Win16>, returned: &Returned) -> Result<u32, End> {
    let [number, word, far] = returned.keep[..] else { return Err(state("既定の手続きの書き戻し")) };
    let (Some(fields), Some(at)) = (message::written(number, word), returned.scratch.first()) else { return Err(state("既定の手続きの書き戻し")) };
    let wide = guest::bytes(ctx, *at, layout::wide_len(fields))?;
    guest::narrowed_to(ctx, far, fields, &wide)?;
    Ok(returned.value)
}
