//! ダイアログの項目の関数 (GetDlgItem・SetDlgItemTextA・GetDlgItemTextA・W、SendDlgItemMessageA・W、SetDlgItemTextW) と単位の関数 (MapDialogRect・GetDialogBaseUnits)。

use sake::win::args::FromArg;
use sake::win::portable::{MessageWparam, ProcedureLparam};
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::args::{Bool32, DataLength, Lparam, MessageNumber, Number, Wparam};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use sake::win::{Reply, state};
use sake_num::{Absent, OrAbsent};
use sake_user32_core::tabbing::{self, Found, Start, Way};
use sake_user32_core::template::Styles;
use super::super::{Hwnd, Rect};
use super::{SYSTEM_BASE_UNITS, Units, base, child_by_id, modal, to_pixels};

/// WS_EX_CONTROLPARENT。
const WS_EX_CONTROLPARENT: u32 = 0x0001_0000;

/// ダイアログの項目と単位の関数。
pub static APIS: [Api; 10] = [
    row!(User32, "GetDlgItem", portable get_dlg_item),
    row!(User32, "GetNextDlgTabItem", get_next_dlg_tab_item),
    row!(User32, "SetDlgItemTextA", portable set_dlg_item_text_a),
    row!(User32, "GetDlgItemTextA", portable get_dlg_item_text_a),
    row!(User32, "SendDlgItemMessageA", send_dlg_item_message_a),
    row!(User32, "SetDlgItemTextW", set_dlg_item_text_w),
    row!(User32, "GetDlgItemTextW", get_dlg_item_text_w),
    row!(User32, "SendDlgItemMessageW", send_dlg_item_message_w),
    row!(User32, "MapDialogRect", map_dialog_rect),
    row!(User32, "GetDialogBaseUnits", get_dialog_base_units, crate::frame::FirstUse::BOTH),
];

/// # 契約
/// - 拒む: 最後のエラーを書く kome の失敗なら `End`
/// - 後: 番号 `id` の子。無ければ ERROR_CONTROL_ID_NOT_FOUND、無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で NULL @test(sake::guests dialog::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Number)) -> Result<Reply, End>)]
fn get_dlg_item(ctx: &mut Ctx<'_, '_, User>, (hwnd, id): (Hwnd, Number)) -> Result<Reply, End> {
    match item(ctx, hwnd.0, id.0, 0)? {
        Ok(child) => Ok(Reply::Return(child.0)),
        Err(reply) => Ok(reply),
    }
}

/// ダイアログ `dialog` の並び: 並びの順の子。中を並べる親は、その子を代わりに並べる。
pub(super) fn listed(user: &User, dialog: Hwnd, api: &'static str) -> Result<(Vec<Hwnd>, Vec<bool>), End> {
    collected(user, dialog, api, Hidden::Leaf)
}

/// 隠れた WS_EX_CONTROLPARENT の子の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hidden {
    /// 中を並べず、自身を並べる (Tab キーの移り先)。
    Leaf,
    /// 中を代わりに並べる (既定の押しボタンを探す一周。隠れたプロパティシートのページの中のボタンも問う。guest/sheettabs.golden)。
    Descend,
}

/// [`listed`] の、隠れた親の扱いを選ぶ形。
pub(super) fn collected(user: &User, dialog: Hwnd, api: &'static str, hidden: Hidden) -> Result<(Vec<Hwnd>, Vec<bool>), End> {
    let children = |hwnd: Hwnd| user.window(hwnd.0).map(|window| window.children.iter().rev().copied().collect::<Vec<_>>()).absent_default(Absent::NotFound);
    let (mut found, mut stops) = (Vec::new(), Vec::new());
    let mut rest = children(dialog);
    while let Some(child) = rest.pop() {
        let Some(window) = user.window(child.0) else { continue };
        match tabbing::node(Styles { style: window.style, ex_style: window.ex_style }) {
            tabbing::Node::Parent => rest.extend(children(child)),
            tabbing::Node::Leaf { .. } if hidden == Hidden::Descend && !window.visible() && window.ex_style & WS_EX_CONTROLPARENT != 0 => {
                rest.extend(children(child));
            }
            tabbing::Node::Leaf { stop } => {
                found.push(child);
                stops.push(stop);
            }
            tabbing::Node::DisabledParent => return Err(unsupported(api, User32Case::DialogDisabledParent)),
        }
    }
    Ok((found, stops))
}

/// `hwnd` が `ancestor` の子孫か。
fn under(user: &User, hwnd: Hwnd, ancestor: Hwnd) -> bool {
    let mut at = hwnd;
    while let Some(parent) = user.parent_of(at) {
        if parent == ancestor {
            return true;
        }
        at = parent;
    }
    false
}

/// GetNextDlgTabItem。決まりは [`sake_user32_core::tabbing`]。
///
/// # 契約
/// - 拒む: 使えない WS_EX_CONTROLPARENT の子、並びに無い起点で WS_TABSTOP の無いダイアログなら `End`
/// - 後: 次か前の WS_TABSTOP のコントロール (最後のエラーは変えない)。ダイアログの子孫でない起点は NULL。無いウィンドウは
///   ERROR_INVALID_WINDOW_HANDLE で NULL @test(sake::guests dlgnext::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Hwnd, Bool32)) -> Result<Reply, End>)]
fn get_next_dlg_tab_item(ctx: &mut Ctx<'_, '_, User>, (dialog, control, previous): (Hwnd, Hwnd, Bool32)) -> Result<Reply, End> {
    const API: &str = "GetNextDlgTabItem";
    if let Err(reply) = super::super::api::window_or_fail(ctx, dialog.0, 0)? {
        return Ok(reply);
    }
    if control.0 != 0 && let Err(reply) = super::super::api::window_or_fail(ctx, control.0, 0)? {
        return Ok(reply);
    }
    let user = ctx.dll();
    if control.0 != 0 && control != dialog && !under(user, control, dialog) {
        return Ok(Reply::Return(0));
    }
    let (found, stops) = listed(user, dialog, API)?;
    let start = if control.0 == 0 || control == dialog {
        Start::Dialog
    } else {
        match found.iter().position(|one| *one == control) {
            Some(at) => Start::Listed(at),
            None => Start::Unlisted,
        }
    };
    let way = if previous.0 == 0 { Way::Next } else { Way::Previous };
    let answer = match tabbing::walk(&stops, start, way).ok_or(unsupported(API, User32Case::DialogNoTabStop))? {
        Found::Nothing => 0,
        Found::Start => control.0,
        Found::At(at) => found.get(at).map(|one| one.0).ok_or(state("並びの外の答え"))?,
    };
    Ok(Reply::Return(answer))
}

/// 親 `hwnd` の番号 `id` の子。無ければ最後のエラーを書いて `value` を返す答え。
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32, u32) -> Result<Result<Hwnd, Reply>, End>)]
pub(super) fn item(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, id: u32, value: u32) -> Result<Result<Hwnd, Reply>, End> {
    if let Err(reply) = super::super::api::window_or_fail(ctx, hwnd, value)? {
        return Ok(Err(reply));
    }
    match child_by_id(&ctx.dll().windows, Hwnd(hwnd), id) {
        Some(child) => Ok(Ok(child)),
        None => Ok(Err(ctx.fail(WinError::CONTROL_ID_NOT_FOUND, value)?)),
    }
}

/// # 契約
/// - 拒む: SetWindowTextA の拒むもの
/// - 後: 子があれば最後のエラーを 0 にして WM_SETTEXT を送った答え。無い子は ERROR_CONTROL_ID_NOT_FOUND で FALSE @test(sake::guests dialog::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Number, Va)) -> Result<Reply, End>)]
fn set_dlg_item_text_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, text): (Hwnd, Number, Va)) -> Result<Reply, End> {
    match item(ctx, hwnd.0, id.0, FALSE)? {
        Ok(child) => {
            // 子があれば最後のエラーを 0 にする (Windows 実機 guest/dialog.golden の settext.error)。
            ctx.set_last_error(WinError::SUCCESS)?;
            super::super::wintext::set_window_text_a(ctx, (child, text))
        }
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: GetWindowTextA の拒むもの
/// - 後: 子の GetWindowTextA の答え。無い子は入れ物の先頭を 0 にし (大きさが 0 でなければ)、ERROR_CONTROL_ID_NOT_FOUND で 0 @test(sake::guests dialog::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Number, Va, DataLength)) -> Result<Reply, End>)]
fn get_dlg_item_text_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, buffer, size): (Hwnd, Number, Va, DataLength)) -> Result<Reply, End> {
    match item(ctx, hwnd.0, id.0, 0)? {
        Ok(child) => super::super::wintext::get_window_text_a(ctx, (child, buffer, size)),
        Err(reply) => {
            if size.0 != 0
                && let Err(fault) = ctx.write_or_raise(buffer, &[0])?
            {
                return Ok(fault);
            }
            Ok(reply)
        }
    }
}

/// # 契約
/// - 拒む: SendMessageA の拒むもの
/// - 後: 子へメッセージを送った答え。無い子は ERROR_CONTROL_ID_NOT_FOUND で 0 @test(sake::guests dialog::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Number, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
fn send_dlg_item_message_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, message, wparam, lparam): (Hwnd, Number, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    match item(ctx, hwnd.0, id.0, 0)? {
        Ok(child) => super::super::msg::send_message_a(ctx, (child, message, MessageWparam::from_arg(wparam.0), ProcedureLparam::from_arg(lparam.0))),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: SetWindowTextW の拒むもの
/// - 後: 子があれば WM_SETTEXT を送った答え (最後のエラーは変えない)。無い子は ERROR_CONTROL_ID_NOT_FOUND で FALSE @test(sake::guests dlgtextw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Number, Va)) -> Result<Reply, End>)]
fn set_dlg_item_text_w(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, text): (Hwnd, Number, Va)) -> Result<Reply, End> {
    match item(ctx, hwnd.0, id.0, FALSE)? {
        // W 版は最後のエラーを変えない (A 版は 0 にする。guest/dlgtextw.golden の set.japanese)。
        Ok(child) => super::super::wintext::set_window_text_w(ctx, (child, text)),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: GetWindowTextW の拒むもの
/// - 後: 子の GetWindowTextW の答え。無い子は入れ物の先頭を 0 にし (大きさが 0 でなければ)、ERROR_CONTROL_ID_NOT_FOUND で 0 @test(sake::guests dlgtextw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Number, Va, DataLength)) -> Result<Reply, End>)]
fn get_dlg_item_text_w(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, buffer, size): (Hwnd, Number, Va, DataLength)) -> Result<Reply, End> {
    match item(ctx, hwnd.0, id.0, 0)? {
        Ok(child) => super::super::wintext::get_window_text_w(ctx, (child, buffer, size)),
        Err(reply) => {
            if size.0 != 0
                && let Err(fault) = ctx.write_or_raise(buffer, &[0, 0])?
            {
                return Ok(fault);
            }
            Ok(reply)
        }
    }
}

/// # 契約
/// - 拒む: SendMessageW の拒むもの
/// - 後: 子へメッセージを送った答え。無い子は ERROR_CONTROL_ID_NOT_FOUND で 0 @test(sake::guests dlgtextw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Number, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
fn send_dlg_item_message_w(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, message, wparam, lparam): (Hwnd, Number, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    match item(ctx, hwnd.0, id.0, 0)? {
        Ok(child) => super::super::msgw::send_message_w(ctx, (child, message, MessageWparam::from_arg(wparam.0), ProcedureLparam::from_arg(lparam.0))),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: ダイアログでないウィンドウなら `End`
/// - 後: RECT の四つを基準の単位で画素にして書き ([`to_pixels`] の左右と上下)、TRUE。読み書きできなければ access violation @test(sake::guests dialog::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va)) -> Result<Reply, End>)]
fn map_dialog_rect(ctx: &mut Ctx<'_, '_, User>, (hwnd, rect): (Hwnd, Va)) -> Result<Reply, End> {
    if let Err(reply) = super::super::api::window_or_fail(ctx, hwnd.0, FALSE)? {
        return Ok(reply);
    }
    let units = modal(ctx.dll(), hwnd).map(|modal| modal.units).ok_or(unsupported("MapDialogRect", User32Case::MapNonDialog))?;
    let given = match ctx.read_or_raise::<Rect>(rect)? {
        Ok(given) => given,
        Err(reply) => return Ok(reply),
    };
    let [left, top, right, bottom] = to_pixels(Units { x: given.left, y: given.top, cx: given.right, cy: given.bottom }, base(units));
    let mapped = Rect { left, top, right, bottom };
    if let Err(reply) = ctx.write_or_raise(rect, &mapped.bytes())? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 後: 系の書体の基準の単位 0x00100008 (縦 16、横 8。Windows 実機 guest/dialog.golden の base.units) @test(sake::guests dialog::the_default_host_matches_windows)
const fn get_dialog_base_units(_: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(SYSTEM_BASE_UNITS))
}
