//! 画面の設定: 設定の列挙 ([`sake_user32_core::screenmode`]) と、装置の列挙 (`devices`) と、ChangeDisplaySettingsA (試しは `change`、画面を替えるのは `switch`)。

pub(crate) mod switch;
pub(crate) mod fullscreen;
pub(crate) mod occupy;

use sake_geom::Size;
use sake::win::ctx::Ctx;
use sake::run::Screen;
use sake::win::step::Guest;
use sake_user32_core::screenmode::{self, Screens, View};
use crate::User;
use sake::win::api::Api;
use self::switch::changer;
use sake_user32_core::screenchange::{ChangeDisplaySettingsA, ChangeDisplaySettingsExA, ChangeDisplaySettingsExW, ChangeDisplaySettingsW};
use sake_user32_core::displayconfig::{self, display_config_get_device_info};
use sake_user32_core::displaydevices::{self, enum_display_devices_a, enum_display_devices_w};

/// 画面の設定の関数。
pub static APIS: [Api; 13] = [
    row!(User32, "ChangeDisplaySettingsA", step(changer) ChangeDisplaySettingsA),
    row!(User32, "ChangeDisplaySettingsExA", step(changer) ChangeDisplaySettingsExA),
    row!(User32, "ChangeDisplaySettingsExW", step(changer) ChangeDisplaySettingsExW),
    row!(User32, "ChangeDisplaySettingsW", step(changer) ChangeDisplaySettingsW),
    row!(User32, "DisplayConfigGetDeviceInfo", pure(configured) display_config_get_device_info, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetDisplayConfigBufferSizes", pure(configured) displayconfig::get_display_config_buffer_sizes, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "QueryDisplayConfig", pure(configured) displayconfig::query_display_config, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "EnumDisplayDevicesA", narrow pure(listed) enum_display_devices_a, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "EnumDisplayDevicesW", narrow pure(listed) enum_display_devices_w, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "EnumDisplaySettingsA", pure(modes) screenmode::enum_display_settings_a),
    row!(User32, "EnumDisplaySettingsExA", pure(modes) screenmode::enum_display_settings_ex_a),
    row!(User32, "EnumDisplaySettingsExW", pure(modes) screenmode::enum_display_settings_ex_w),
    row!(User32, "EnumDisplaySettingsW", pure(modes) screenmode::enum_display_settings_w),
];

/// 画面のビット数。
const BITS: u32 = 32;
pub use sake_user32_core::screenmode::{DEPTHS, SIZES};

/// 画面 `screen` の幅と高さ。
///
/// # 契約
/// - 後: [`Screen::size`] の二つの語 @test(sake::guests screendev::the_default_host_matches_windows)
pub(crate) const fn pixels(screen: Screen) -> Size<u32> {
    let Size { width, height } = screen.size();
    Size { width: width.cast_unsigned(), height: height.cast_unsigned() }
}

fn modes<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let (now, home) = (pixels(ctx.dll().desktop.screen()), pixels(ctx.dll().desktop.home));
    let (wide_program, process) = (ctx.view().is_wide(), ctx.process());
    let (_, _, _, env) = ctx.layers();
    View { screens: Screens { now, home }, wide_program, guest: Guest::new(env, process) }
}

fn configured<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> displayconfig::View<'a> {
    let (now, home) = (pixels(ctx.dll().desktop.screen()), pixels(ctx.dll().desktop.home));
    let process = ctx.process();
    let (_, _, _, env) = ctx.layers();
    displayconfig::View { now, home, guest: Guest::new(env, process) }
}

fn listed<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> displaydevices::View<'a> {
    let process = ctx.process();
    let (_, _, _, env) = ctx.layers();
    displaydevices::View { guest: Guest::new(env, process) }
}
