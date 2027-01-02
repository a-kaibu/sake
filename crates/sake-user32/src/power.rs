//! 電源の設定の知らせの関数の表 ([`sake_user32_core::power`])。登録した時の知らせは、受け手が次に取り出すときに手続きへ渡る。

use sake::end::End;
use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::step::{Guest as Caller, concluded};
use sake::win::Reply;
use sake_user32_core::power::{self, Registrations, Setting, View};
use sake_winapi::args::{Handle, Hwnd, Number};
use sake_winapi::guest::Ptr;

use crate::User;
use crate::seq::{Check, Param, Send, Step};

/// 電源の知らせの番号。
const WM_POWERBROADCAST: u32 = 0x0218;
/// 電源の設定が変わった。
const PBT_POWERSETTINGCHANGE: u32 = 0x8013;

/// 関数の表。
pub static APIS: [Api; 2] = [
    row!(User32, "RegisterPowerSettingNotification", portable register),
    row!(User32, "UnregisterPowerSettingNotification", pure(registrations) power::unregister),
];

fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>, told: &'a mut Vec<(Hwnd, Setting)>) -> View<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    View { registrations: &mut user.digitizer.power, windows: &user.windows, guest: Caller::new(env, process), told }
}

fn registrations<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> &'a mut Registrations {
    &mut ctx.dll_mut().digitizer.power
}

/// RegisterPowerSettingNotification。知らせは受け手の列の、他から来た処理の終わりへ積む。
///
/// # 契約
/// - 拒む: [`power::register`] の拒む使い方
/// - 後: [`power::register`] の答え @test(sake::guests power::the_default_host_matches_windows)
fn register(ctx: &mut Ctx<'_, '_, User>, (recipient, guid, flags): (Handle, Ptr, Number)) -> Result<Reply, End> {
    let mut told = Vec::new();
    let outcome = power::register(view(ctx, &mut told), (recipient, guid, flags));
    for (hwnd, setting) in told {
        let send = Send { hwnd, message: WM_POWERBROADCAST, wparam: Param::Value(PBT_POWERSETTINGCHANGE), lparam: Param::PowerSetting(setting), check: Check::Nothing };
        let (user, _, env) = ctx.parts();
        crate::input::deliver(user, env, hwnd, vec![Step::Send(send)])?;
    }
    concluded(ctx, "RegisterPowerSettingNotification", outcome)
}
