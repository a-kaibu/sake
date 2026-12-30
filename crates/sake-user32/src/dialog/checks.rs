//! ダイアログの項目の関数の表の行と、純粋な処理の借りる状態。処理は [`sake_user32_core::dialog`]。

use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_user32_core::dialog::calls::{CheckDlgButton, CheckRadioButton, GetDlgItemInt, IsDlgButtonChecked, Items, SetDlgItemInt};
use sake_user32_core::dialog::state::Mapping;

use crate::User;

/// 項目の数とチェックの関数。
pub static APIS: [Api; 5] = [
    row!(User32, "SetDlgItemInt", step(dialog_items) SetDlgItemInt),
    row!(User32, "GetDlgItemInt", step(dialog_items) GetDlgItemInt),
    row!(User32, "CheckDlgButton", step(dialog_items) CheckDlgButton),
    row!(User32, "CheckRadioButton", step(dialog_items) CheckRadioButton),
    row!(User32, "IsDlgButtonChecked", step(dialog_items) IsDlgButtonChecked),
];

/// 項目の関数の借りる状態。
pub(super) fn dialog_items<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Items<'a> {
    let (thread, process) = (ctx.thread(), ctx.process());
    let (user, _, _, env) = ctx.layers();
    Items { windows: &user.windows, handles: user, thread, guest: Guest::new(env, process) }
}

/// MapDialogRect の借りる状態。
pub(super) fn dialog_mapping<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Mapping<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    Mapping { windows: &user.windows, handles: user, dialogs: user, guest: Guest::new(env, process) }
}
