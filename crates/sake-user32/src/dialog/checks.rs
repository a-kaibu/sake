//! ダイアログの項目の数とチェックの関数の表の行。処理は [`sake_user32_core::dialog::calls`]。

use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_user32_core::dialog::calls::{CheckDlgButton, CheckRadioButton, GetDlgItemInt, IsDlgButtonChecked, Items, SetDlgItemInt};

use crate::User;

/// 項目の数とチェックの関数。
pub static APIS: [Api; 5] = [
    row!(User32, "SetDlgItemInt", step(items) SetDlgItemInt),
    row!(User32, "GetDlgItemInt", step(items) GetDlgItemInt),
    row!(User32, "CheckDlgButton", step(items) CheckDlgButton),
    row!(User32, "CheckRadioButton", step(items) CheckRadioButton),
    row!(User32, "IsDlgButtonChecked", step(items) IsDlgButtonChecked),
];

/// 項目の関数の借りる状態。
fn items<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Items<'a> {
    let (thread, process) = (ctx.thread(), ctx.process());
    let (user, _, _, env) = ctx.layers();
    Items { windows: &user.windows, handles: user, thread, guest: Guest::new(env, process) }
}
