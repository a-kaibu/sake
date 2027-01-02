//! user32 の画面 (モニター) の関数: EnumDisplayMonitors・GetMonitorInfoA・W・MonitorFromPoint・MonitorFromRect・
//! MonitorFromWindow。問い合わせの処理と規則は [`sake_user32_core::monitors`]。
//!

use sake::win::ctx::Ctx;
use crate::User;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake::win::api::Api;
use sake::win::callback::{Arg, Callback};
use sake::win::Reply;
use sake_save::Save;
use core::fmt::Debug;
use sake_user32_core::monitors::{self, EnumDisplayMonitors, View, Visit};
use sake_user32_core::stray::Strays;
use sake::end::End;

pub use sake_user32_core::monitors::PRIMARY;
pub(super) use sake_user32_core::monitors::on_screen;

/// 画面の関数。
pub static APIS: [Api; 6] = [
    row!(User32, "EnumDisplayMonitors", narrow step(view) EnumDisplayMonitors, crate::frame::FirstUse::BOTH),
    row!(User32, "GetMonitorInfoA", pure(view) monitors::get_monitor_info_a),
    row!(User32, "GetMonitorInfoW", pure(view) monitors::get_monitor_info_w),
    row!(User32, "MonitorFromPoint", narrow pure(view) monitors::monitor_from_point, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "MonitorFromRect", pure(view) monitors::monitor_from_rect, crate::frame::FirstUse::SIZED),
    row!(User32, "MonitorFromWindow", pure(view) monitors::monitor_from_window),
];

/// 問い合わせの借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    let user: &User = user;
    let screen = user.desktop.screen();
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    View { screen, work: super::spi::work_area(screen), windows: &user.windows, strays, guest: Guest::new(env, process) }
}

impl Carry<User> for Visit {
    fn carry<N: Save + Clone + Debug + 'static>(self, _: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let args = vec![Arg::Value(PRIMARY), Arg::Value(0), Arg::Block(self.rect.bytes().to_vec()), Arg::Value(self.data)];
        Ok(Carried::Later(Reply::Call(Callback { target: self.target.get(), args: args.into(), then: keep.then() })))
    }

    fn received(arrived: Arrived<'_>) -> Result<u32, End> {
        arrived.result()
    }
}
