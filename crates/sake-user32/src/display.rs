//! 画面の設定: 設定の列挙 ([`sake_user32_core::screenmode`]) と、装置の列挙 (`devices`) と、ChangeDisplaySettingsA (試しは `change`、画面を替えるのは `switch`)。

pub(crate) mod change;
mod devices;
pub(crate) mod switch;
pub(crate) mod fullscreen;

use sake::win::ctx::Ctx;
use sake::run::Screen;
use sake::win::step::Guest;
use sake_user32_core::screenmode::{self, Screens, View};
use crate::User;
use sake::win::api::Api;
use self::change::change_display_settings_a;
use self::devices::{enum_display_devices_a, enum_display_devices_w};

/// 画面の設定の関数。
pub static APIS: [Api; 7] = [
    row!(User32, "ChangeDisplaySettingsA", change_display_settings_a),
    row!(User32, "EnumDisplayDevicesA", enum_display_devices_a),
    row!(User32, "EnumDisplayDevicesW", enum_display_devices_w),
    row!(User32, "EnumDisplaySettingsA", pure(modes) screenmode::enum_display_settings_a),
    row!(User32, "EnumDisplaySettingsExA", pure(modes) screenmode::enum_display_settings_ex_a),
    row!(User32, "EnumDisplaySettingsExW", pure(modes) screenmode::enum_display_settings_ex_w),
    row!(User32, "EnumDisplaySettingsW", pure(modes) screenmode::enum_display_settings_w),
];

/// ただ一つの画面の装置の名 (EnumDisplayDevicesA の DeviceName、GetMonitorInfoA の szDevice、GetAdapterIdentifier の DeviceName)。
const DEVICE: &[u8] = b"\\\\.\\DISPLAY1";
/// DEVMODEA の dmSize と dmBitsPerPel の位置。
const DM_SIZE: u32 = 36;
const DM_BITS: u32 = 104;
/// 画面のビット数。
const BITS: u32 = 32;
pub use sake_user32_core::screenmode::{DEPTHS, SIZES};

/// 画面 `screen` の幅と高さ。
///
/// # 契約
/// - 後: [`Screen::size`] の二つの語 @test(sake::guests screendev::the_default_host_matches_windows)
const fn pixels(screen: Screen) -> (u32, u32) {
    let (width, height) = screen.size();
    (width.cast_unsigned(), height.cast_unsigned())
}

fn modes<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let (now, home) = (pixels(ctx.dll().desktop.screen()), pixels(ctx.dll().desktop.home));
    let (wide_program, process) = (ctx.view().is_wide(), ctx.process());
    let (_, _, _, env) = ctx.layers();
    View { screens: Screens { now, home }, wide_program, guest: Guest::new(env, process) }
}
