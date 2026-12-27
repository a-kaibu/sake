//! DefDlgProcA: ダイアログの手続きを呼び、その答えか既定の処理の答えを返す。

use crate::seq::Words;
use crate::api::procedure_args;
use sake_user32_core::le::dword;
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::args::{Lparam, MessageNumber, Wparam};
use crate::then::UserThen;
use sake::win::callback::{Arg, Callback};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use crate::derived::WM_CHANGEUISTATE;
use crate::input::WM_ACTIVATE;
use crate::seq::{Done, Send, Step};
use crate::{Hwnd, control};
use sake::win::{Reply, state};
use sake_num::{Absent, OrAbsent};
use super::{DM_GETDEFID, DM_SETDEFID, DWLP_DLGPROC, DWLP_MSGRESULT, WM_INITDIALOG};
use super::{first_tab_stop, modal, own_class, put_word};

/// DC_HASDEFID。
const DC_HASDEFID: u32 = 0x534B;
/// WM_NCDESTROY。
const WM_NCDESTROY: u32 = 0x0082;

/// # 契約
/// - 拒む: ダイアログの欄の無いウィンドウなら `End`
/// - 後: ゲストのクラスのウィンドウは [`own_class::default`]。ダイアログは DWLP_MSGRESULT を 0 にし、DWLP_DLGPROC の手続きがあれば呼んで [`def_dlg_returned`] へ続ける。無ければ既定の処理 @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 既定の処理の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(super) fn def_dlg_proc_a(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    def_dlg_proc(ctx, false, args)
}

/// # 契約
/// - 拒む: [`def_dlg_proc_a`] の拒むもの
/// - 後: [`def_dlg_proc_a`] の、既定の処理が DefWindowProcW のもの (W 版で作ったダイアログの手続き) @test(sake::guests dlgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 既定の処理の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(super) fn def_dlg_proc_w(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    def_dlg_proc(ctx, true, args)
}

/// [`def_dlg_proc_a`] と [`def_dlg_proc_w`] の中身。`wide` なら既定の処理は W 版。
///
/// # 契約
/// - 拒む: ダイアログの欄の無いウィンドウなら `End`
/// - 後: [`def_dlg_proc_a`] の後のとおり @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 既定の処理の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, bool, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
fn def_dlg_proc(ctx: &mut Ctx<'_, '_, User>, wide: bool, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    let handle = hwnd;
    if modal(ctx.dll(), handle).is_none() {
        return own_class::default(ctx, handle, message.0, wparam.0, lparam.0);
    }
    let window = ctx.dll_mut().windows.get_mut(handle).ok_or(state("ダイアログが無い"))?;
    put_word(&mut window.extra, DWLP_MSGRESULT, 0);
    let dlgproc = dword(&window.extra, DWLP_DLGPROC);
    if dlgproc == 0 {
        return default(ctx, wide, handle, message.0, wparam.0, lparam.0);
    }
    let args = procedure_args(hwnd, message.0, Arg::Value(wparam.0), Arg::Value(lparam.0));
    Ok(Reply::Call(Callback { target: dlgproc, args, then: UserThen::DefDlg { hwnd: handle, message: message.0, wparam: wparam.0, lparam: lparam.0, wide }.then() }))
}

/// ダイアログの手続きの答えをそのまま返すメッセージ (WM_CTLCOLOR*・WM_COMPAREITEM・WM_VKEYTOITEM・WM_CHARTOITEM・WM_QUERYDRAGICON・WM_INITDIALOG)。
///
/// # 契約
/// - 後: その六種なら真 @kani(user_dialog_direct_results)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[must_use]
pub const fn direct_result(message: u32) -> bool {
    matches!(message, 0x0132..=0x0138 | 0x0039 | 0x002E | 0x002F | 0x0037 | WM_INITDIALOG)
}

/// DefDlgProcA の続き: ダイアログの手続きの答え `result` を受ける。
///
/// # 契約
/// - 拒む: 既定の処理の拒むもの
/// - 後: 0 なら (ダイアログが残っていれば) 既定の処理、0 でなければ [`direct_result`] のメッセージと壊されたダイアログは答えを、他は DWLP_MSGRESULT を返す @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 既定の処理の失敗
///
/// 篩型で絞らない: メッセージの番号と引数と答えはどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, bool, Hwnd, u32, u32, u32, u32) -> Result<Reply, End>)]
pub(crate) fn def_dlg_returned(ctx: &mut Ctx<'_, '_, User>, wide: bool, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32, result: u32) -> Result<Reply, End> {
    let Some(window) = ctx.dll().window(hwnd.0) else {
        return Ok(Reply::Return(result));
    };
    if result == 0 {
        return default(ctx, wide, hwnd, message, wparam, lparam);
    }
    if direct_result(message) {
        return Ok(Reply::Return(result));
    }
    Ok(Reply::Return(dword(&window.extra, DWLP_MSGRESULT)))
}

/// ダイアログの既定の処理。
///
/// # 契約
/// - 拒む: 既定の押しボタンの無い DM_GETDEFID、DefWindowProcA の拒むものなら `End`
/// - 後: WM_SETFONT と WM_INITDIALOG は 0、WM_GETFONT はダイアログのフォント、DM_GETDEFID は既定の押しボタンの番号と DC_HASDEFID、
///   WM_SETCURSOR はカーソルを矢印にして 0、WM_SETFOCUS は終わっていなければ最初の WS_TABSTOP の子へ WM_GETDLGCODE を問うてからフォーカスを渡し (Windows 実機 guest/dlgfocus.golden)、WM_ERASEBKGND は WM_CTLCOLORDLG の答えのブラシで塗って 1、WM_PARENTNOTIFY は何もせず 0 (DefWindowProcA と同じく子の知らせを受けるだけ)、WM_NCDESTROY はテンプレートの書体のフォントを消してから DefWindowProcA
///   (Windows 実機 guest/dialog.golden の font.after)。他は DefWindowProcA @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DefWindowProcA の失敗
///
/// 篩型で絞らない: メッセージの番号と引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, bool, Hwnd, u32, u32, u32) -> Result<Reply, End>)]
fn default(ctx: &mut Ctx<'_, '_, User>, wide: bool, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Result<Reply, End> {
    const API: &str = "DefDlgProcA";
    let flags = ctx.dll().message_boxes.get(&hwnd).copied();
    if let Some(kind) = flags.and_then(sake_user32_core::msgbox::kind)
        && let Some(reply) = crate::msgbox::default(ctx, hwnd, kind, message, wparam)?
    {
        return Ok(reply);
    }
    let modal = modal(ctx.dll(), hwnd).ok_or(state("ダイアログの状態が無い"))?;
    match message {
        control::WM_SETFONT | WM_INITDIALOG | crate::child::WM_PARENTNOTIFY => Ok(Reply::Return(0)),
        control::WM_GETFONT => Ok(Reply::Return(modal.font)),
        DM_GETDEFID => match super::modal(ctx.dll(), super::default_id::root(ctx.dll(), hwnd)).map(|outer| outer.def_id).absent(Absent::NotFound, 0) {
            0 => Err(unsupported(API, User32Case::GetDefIdWithoutDefault)),
            id => Ok(Reply::Return(DC_HASDEFID << 16 | (id & 0xFFFF))),
        },
        DM_SETDEFID => super::default_id::set(ctx, hwnd, wparam),
        // 覚えたフォーカスの無いダイアログは、活性になってもフォーカスを動かさない (Windows 実機 guest/dlgheld.golden)。
        WM_ACTIVATE if wparam & 0xFFFF != 0 && modal.focus.is_none() => Ok(Reply::Return(0)),
        // 覚えた子のあるダイアログは、活性になるとその子へ戻し、自分へは移さない (Windows 実機 guest/dlgfront.golden)。
        WM_ACTIVATE if wparam & 0xFFFF != 0 && modal.ended.is_none() && modal.focus.is_some_and(|saved| crate::family::descendants(ctx.dll(), hwnd).contains(&saved)) => {
            let thread = ctx.at().thread;
            let steps = modal.focus.into_iter().map(Step::Focus).collect();
            crate::seq::run(ctx, thread, steps, Done::Value(0))
        }
        // フォーカスを得たら最初の WS_TABSTOP の子へ渡す。終わったダイアログは持ったまま (Windows 実機 guest/dxmenu.golden)。
        crate::seq::WM_SETFOCUS if modal.ended.is_none() => {
            if crate::family::shown(ctx.dll(), hwnd) {
                return Err(unsupported(API, User32Case::DialogFocusElsewhere));
            }
            let first = first_tab_stop(ctx.dll(), hwnd).ok_or(unsupported(API, User32Case::DialogWithoutTabStop))?;
            let thread = ctx.at().thread;
            crate::seq::run(ctx, thread, vec![Step::Send(Send::values(first, Words { message: control::WM_GETDLGCODE, wparam: 0, lparam: 0 })), Step::Focus(first)], Done::Value(0))
        }
        // ダイアログとコントロールのクラスのカーソルは矢印 (子の上でも、親のダイアログが決める)。
        crate::retrieve::WM_SETCURSOR => {
            let thread = ctx.at().thread;
            ctx.dll_mut().cursors.select(thread, Some(crate::cursor::ARROW));
            Ok(Reply::Return(0))
        }
        // 背景はダイアログ自身に色を問うて塗る。
        crate::defproc::WM_ERASEBKGND => own_class::erase(ctx, hwnd, wparam),
        // どちらも sake が送る番号 で、答えは DefWindowProcA のもの。
        WM_CHANGEUISTATE | WM_NCDESTROY => {
            if message == WM_NCDESTROY {
                crate::needs::delete_font(ctx, sake_gdi32::Hgdi(modal.font));
            }
            window_default(ctx, wide, (hwnd, MessageNumber(message), Wparam(wparam), Lparam(lparam)))
        }
        _ => window_default(ctx, wide, (hwnd, MessageNumber(message), Wparam(wparam), Lparam(lparam))),
    }
}

/// ダイアログの既定の処理が任せる DefWindowProc (`wide` なら W 版)。
///
/// # 契約
/// - 拒む: DefWindowProcA・DefWindowProcW の拒むもの
/// - 後: `wide` の版の DefWindowProc @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 既定の処理の失敗
///
/// 篩型で絞らない: 引数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, bool, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
fn window_default(ctx: &mut Ctx<'_, '_, User>, wide: bool, args: (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    if wide { crate::defproc::def_window_proc_w(ctx, args) } else { crate::defproc::def_window_proc_a(ctx, args) }
}
