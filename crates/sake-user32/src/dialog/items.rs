//! ダイアログの項目の関数 (GetDlgItem・SetDlgItemTextA・GetDlgItemTextA・W、SendDlgItemMessageA・W、SetDlgItemTextW) と単位の関数 (MapDialogRect・GetDialogBaseUnits)。

use sake::win::args::FromArg;
use sake::win::portable::{MessageWparam, ProcedureLparam};
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::args::{DataLength, Lparam, MessageNumber, Number, Wparam};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use sake::win::Reply;
use super::super::{Hwnd, Rect};
use super::checks::dialog_items;
use super::{Units, base, child_by_id, modal, to_pixels};
pub(super) use sake_user32_core::dialog::tab::Hidden;
use sake_user32_core::dialog::tab;

/// ダイアログの項目と単位の関数。
pub static APIS: [Api; 10] = [
    row!(User32, "GetDlgItem", pure(dialog_items) tab::get_dlg_item),
    row!(User32, "GetNextDlgTabItem", pure(dialog_items) tab::get_next_dlg_tab_item),
    row!(User32, "SetDlgItemTextA", portable set_dlg_item_text_a),
    row!(User32, "GetDlgItemTextA", portable get_dlg_item_text_a),
    row!(User32, "SendDlgItemMessageA", send_dlg_item_message_a),
    row!(User32, "SetDlgItemTextW", set_dlg_item_text_w),
    row!(User32, "GetDlgItemTextW", get_dlg_item_text_w),
    row!(User32, "SendDlgItemMessageW", send_dlg_item_message_w),
    row!(User32, "MapDialogRect", map_dialog_rect),
    row!(User32, "GetDialogBaseUnits", pure(dialog_items) tab::get_dialog_base_units, crate::frame::FirstUse::BOTH),
];

/// ダイアログ `dialog` の並び: 並びの順の子。中を並べる親は、その子を代わりに並べる。
pub(super) fn listed(user: &User, dialog: Hwnd, api: &'static str) -> Result<(Vec<Hwnd>, Vec<bool>), End> {
    collected(user, dialog, api, Hidden::Leaf)
}

/// [`listed`] の、隠れた親の扱いを選ぶ形。
pub(super) fn collected(user: &User, dialog: Hwnd, api: &'static str, hidden: Hidden) -> Result<(Vec<Hwnd>, Vec<bool>), End> {
    tab::collected(&user.windows, dialog, hidden).map_err(|case| unsupported(api, case))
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
