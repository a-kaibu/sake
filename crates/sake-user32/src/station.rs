//! デスクトップとウィンドウステーションの関数。処理は [`sake_user32_core::station`]。

use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_user32_core::station::{self, View};
use crate::User;

/// 関数の表。
pub static APIS: [Api; 4] = [
    row!(User32, "GetProcessWindowStation", pure(view) station::get_process_window_station),
    row!(User32, "GetThreadDesktop", pure(view) station::get_thread_desktop),
    row!(User32, "GetUserObjectInformationA", pure(view) station::get_user_object_information_a),
    row!(User32, "GetUserObjectInformationW", pure(view) station::get_user_object_information_w),
];

/// この関数の借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let process = ctx.process();
    let (user, _, core, env) = ctx.layers();
    View { session: core, handed: &mut user.station, guest: Guest::new(env, process) }
}
