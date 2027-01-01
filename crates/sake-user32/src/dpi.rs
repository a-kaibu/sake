//! DPI の関数。処理は [`sake_user32_core::dpi`]。CI の Windows の画面は倍率 100% なので、DPI を意識する実行ファイルにも
//! 意識しないものにも画面の DPI は 96 に見える (guest/dpisys.golden)。
//!
//! 意識の文脈の関数は、この後の最初の GetSystemMetrics の準備を変えない (guest/dpiafter.golden)。DPI を指定して寸法を聞く関数は
//! GetSystemMetrics と準備を共にする (guest/dpiafter2.golden・dpiafter3.golden・dpiafter4.golden)。最初の SM_CXSIZE と
//! SPI_GETNONCLIENTMETRICS の準備の共有は [`sake_user32_core::dpi::prepared`]。

use core::fmt::Debug;

use sake::end::End;
use sake_save::Save;
use sake::win::api::Api;
use sake::win::args::{Handle, Hwnd};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep, concluded};
use sake::win::Reply;
use sake_kernel32::whom::is_process;
use sake_user32_core::dpi::calls::{self, Aware, DeclaredManifest, Handles, View};
use sake_user32_core::dpi::shared;

use crate::User;
use crate::frame::FrameEra;

/// 関数の表。
pub static APIS: [Api; 17] = [
    row!(User32, "GetDpiForSystem", pure(crate::desktop::nothing) sake_user32_core::fixed::get_dpi_for_system, crate::frame::FirstUse::BOTH),
    row!(User32, "GetDpiForWindow", pure(crate::place::states::window_state) sake_user32_core::windowstate::get_dpi_for_window, crate::frame::FirstUse::BOTH),
    row!(User32, "GetThreadDpiAwarenessContext", step(awareness) Aware<calls::GetThread>, crate::frame::FirstUse::BOTH),
    row!(User32, "SetThreadDpiAwarenessContext", step(awareness) Aware<calls::SetThread>, crate::frame::FirstUse::BOTH),
    row!(User32, "GetWindowDpiAwarenessContext", step(awareness) Aware<calls::GetWindow>, crate::frame::FirstUse::BOTH),
    row!(User32, "GetAwarenessFromDpiAwarenessContext", pure(crate::desktop::nothing) calls::awareness_of, crate::frame::FirstUse::BOTH),
    row!(User32, "GetDpiFromDpiAwarenessContext", pure(crate::desktop::nothing) calls::dpi_of, crate::frame::FirstUse::BOTH),
    row!(User32, "AreDpiAwarenessContextsEqual", pure(crate::desktop::nothing) calls::equal, crate::frame::FirstUse::BOTH),
    row!(User32, "IsValidDpiAwarenessContext", pure(crate::desktop::nothing) calls::valid, crate::frame::FirstUse::BOTH),
    row!(User32, "SetProcessDpiAwarenessContext", step(awareness) Aware<calls::SetProcess>, crate::frame::FirstUse::BOTH),
    row!(User32, "SetProcessDPIAware", step(awareness) Aware<calls::SetAware>, crate::frame::FirstUse::CALLED),
    row!(User32, "IsProcessDPIAware", step(awareness) Aware<calls::IsAware>, crate::frame::FirstUse::CALLED),
    row!(User32, "GetSystemDpiForProcess", portable get_process_dpi, crate::frame::FirstUse::BOTH),
    row!(User32, "EnableNonClientDpiScaling", step(awareness) Aware<calls::EnableScaling>, crate::frame::FirstUse::BOTH),
    row!(User32, "GetSystemMetricsForDpi", pure(shared) shared::get_system_metrics_for_dpi, crate::frame::FirstUse::Metrics),
    row!(User32, "AdjustWindowRectExForDpi", pure(shared) shared::adjust_window_rect_ex_for_dpi, crate::frame::FirstUse::Metrics),
    row!(User32, "SystemParametersInfoForDpi", pure(shared) shared::system_parameters_info_for_dpi, crate::frame::FirstUse::Metrics),
];

/// 意識の状態を借りる。
pub(crate) fn awareness<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let thread = ctx.thread();
    let user = ctx.dll_mut();
    View {
        awareness: &mut user.dpi,
        thread,
        next_window: user.next_hwnd,
        desktop: Hwnd(crate::desktop::DESKTOP),
        windows: &user.windows,
        input_windows: &user.ime_windows,
    }
}

impl Carry<User> for DeclaredManifest {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Option<String>, N>, End> {
        let found = sake_kernel32::manifest::manifest(&mut ctx.base())?;
        Ok(Carried::Now(found.map(|found| found.text), keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<String>, End> {
        Err(sake::win::state("その場で済む manifest の頼みに、済んだ知らせが届いた"))
    }
}

fn get_process_dpi(ctx: &mut Ctx<'_, '_, User>, (process,): (Handle,)) -> Result<Reply, End> {
    const API: &str = "GetSystemDpiForProcess";
    let known = is_process(&ctx.base(), process.0);
    let outcome = calls::system_dpi_for_process(Handles { process: known }, (process,));
    concluded(ctx, API, outcome)
}

/// GetSystemMetrics と準備を共にする DPI の寸法の関数の借りる状態。
fn shared<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> shared::View<'a> {
    let (process, screen) = (ctx.process(), ctx.dll().desktop.screen());
    let era = FrameEra::of(ctx.core().subsystem_version);
    let subsystem_major = ctx.core().subsystem_version.major;
    let (user, _, _, env) = ctx.layers();
    shared::View { once: &mut user.local.metrics, other: &mut user.dpi.other, access: &mut user.access, screen, era, subsystem_major, guest: Guest::new(env, process) }
}
