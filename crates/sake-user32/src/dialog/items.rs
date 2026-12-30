//! ダイアログの項目の関数 (GetDlgItem・SetDlgItemTextA・GetDlgItemTextA・W、SendDlgItemMessageA・W、SetDlgItemTextW) と単位の関数 (MapDialogRect・GetDialogBaseUnits)。

use sake_user32_core::dialog::text::{GetDlgItemTextA, GetDlgItemTextW, SetDlgItemTextA, SetDlgItemTextW};
use crate::wintext::titles;
use sake::win::args::FromArg;
use sake::win::portable::{MessageWparam, ProcedureLparam};
use sake::end::End;
use sake::win::api::{Api, unsupported};
use sake::win::args::{Lparam, MessageNumber, Number, Wparam};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use sake::win::Reply;
use super::super::Hwnd;
use super::checks::{dialog_items, dialog_mapping};
use super::child_by_id;
pub(super) use sake_user32_core::dialog::tab::Hidden;
use sake_user32_core::dialog::{state, tab};

/// ダイアログの項目と単位の関数。
pub static APIS: [Api; 10] = [
    row!(User32, "GetDlgItem", pure(dialog_items) tab::get_dlg_item),
    row!(User32, "GetNextDlgTabItem", pure(dialog_items) tab::get_next_dlg_tab_item),
    row!(User32, "SetDlgItemTextA", step(titles) SetDlgItemTextA),
    row!(User32, "GetDlgItemTextA", step(titles) GetDlgItemTextA),
    row!(User32, "SendDlgItemMessageA", send_dlg_item_message_a),
    row!(User32, "SetDlgItemTextW", step(titles) SetDlgItemTextW),
    row!(User32, "GetDlgItemTextW", step(titles) GetDlgItemTextW),
    row!(User32, "SendDlgItemMessageW", send_dlg_item_message_w),
    row!(User32, "MapDialogRect", pure(dialog_mapping) state::map_dialog_rect),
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
/// - 拒む: SendMessageW の拒むもの
/// - 後: 子へメッセージを送った答え。無い子は ERROR_CONTROL_ID_NOT_FOUND で 0 @test(sake::guests dlgtextw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Number, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
fn send_dlg_item_message_w(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, message, wparam, lparam): (Hwnd, Number, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    match item(ctx, hwnd.0, id.0, 0)? {
        Ok(child) => super::super::msgw::send_message_w(ctx, (child, message, MessageWparam::from_arg(wparam.0), ProcedureLparam::from_arg(lparam.0))),
        Err(reply) => Ok(reply),
    }
}
