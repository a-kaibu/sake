//! 装置の付け外しの知らせの登録の表の行と、処理の関数の借りる状態。処理は `sake_user32_core::notices`。

use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake_user32_core::notices::{View, register_device_notification_w, unregister_device_notification};

use crate::User;

/// 関数の表。
pub static APIS: [Api; 2] = [
    row!(User32, "RegisterDeviceNotificationW", narrow pure(view) register_device_notification_w, crate::frame::FirstUse::UNMEASURED, loads Notice),
    row!(User32, "UnregisterDeviceNotification", narrow pure(view) unregister_device_notification, crate::frame::FirstUse::UNMEASURED),
];

fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    View { notices: &mut user.local.notices, guest: sake::win::step::Guest::new(env, process) }
}
