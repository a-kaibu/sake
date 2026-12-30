//! ダイアログの項目の関数 (GetDlgItem・SetDlgItemTextA・GetDlgItemTextA・W、SendDlgItemMessageA・W、SetDlgItemTextW) と単位の関数 (MapDialogRect・GetDialogBaseUnits)。

use sake_user32_core::dialog::text::{GetDlgItemTextA, GetDlgItemTextW, SetDlgItemTextA, SetDlgItemTextW};
use sake_user32_core::dialog::relay::{SendDlgItemMessageA, SendDlgItemMessageW};
use crate::wintext::titles;
use crate::msg::sending;
use sake::win::api::Api;
use super::checks::{dialog_items, dialog_mapping};
use sake_user32_core::dialog::{state, tab};

/// ダイアログの項目と単位の関数。
pub static APIS: [Api; 10] = [
    row!(User32, "GetDlgItem", pure(dialog_items) tab::get_dlg_item),
    row!(User32, "GetNextDlgTabItem", pure(dialog_items) tab::get_next_dlg_tab_item),
    row!(User32, "SetDlgItemTextA", step(titles) SetDlgItemTextA),
    row!(User32, "GetDlgItemTextA", step(titles) GetDlgItemTextA),
    row!(User32, "SendDlgItemMessageA", step(sending) SendDlgItemMessageA),
    row!(User32, "SetDlgItemTextW", step(titles) SetDlgItemTextW),
    row!(User32, "GetDlgItemTextW", step(titles) GetDlgItemTextW),
    row!(User32, "SendDlgItemMessageW", step(sending) SendDlgItemMessageW),
    row!(User32, "MapDialogRect", pure(dialog_mapping) state::map_dialog_rect),
    row!(User32, "GetDialogBaseUnits", pure(dialog_items) tab::get_dialog_base_units, crate::frame::FirstUse::BOTH),
];
