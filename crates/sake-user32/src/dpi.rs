//! DPI の関数。処理は [`sake_user32_core::dpi`]。CI の Windows の画面は倍率 100% なので、DPI を意識する実行ファイルにも
//! 意識しないものにも画面の DPI は 96 に見える (guest/dpisys.golden)。
//!
//! 意識の文脈の関数は、この後の最初の GetSystemMetrics の準備を変えない (guest/dpiafter.golden)。DPI を指定して寸法を聞く関数は
//! GetSystemMetrics と準備を共にする (guest/dpiafter2.golden・dpiafter3.golden・dpiafter4.golden)。最初の SM_CXSIZE と
//! SPI_GETNONCLIENTMETRICS の準備の共有は [`sake_user32_core::dpi::prepared`]。

use sake::end::End;
use sake::win::api::{Api, unsupported};
use sake::guest::Va;
use sake::win::args::{Bool32, Flags, Handle, Hwnd, Index, Number};
use sake::win::ctx::Ctx;
use sake::win::step::{Answer, Guest, Halt, concluded};
use sake::win::{Reply, WinError};
use sake_kernel32::whom::is_process;
use sake_user32_core::dpi::calls::{self, Handles, View};
use sake_user32_core::dpi::sizes::{self, Framing, System, Templates};
use sake_user32_core::dpi::{manifest, metrics, prepared};

use crate::frame::Once;
use crate::cases::User32Case;
use crate::{Encoding, User};

/// 関数の表。
pub static APIS: [Api; 17] = [
    row!(User32, "GetDpiForSystem", portable get_dpi_for_system, crate::frame::FirstUse::BOTH),
    row!(User32, "GetDpiForWindow", portable get_dpi_for_window, crate::frame::FirstUse::BOTH),
    row!(User32, "GetThreadDpiAwarenessContext", portable get_thread_context, crate::frame::FirstUse::BOTH),
    row!(User32, "SetThreadDpiAwarenessContext", portable set_thread_context, crate::frame::FirstUse::BOTH),
    row!(User32, "GetWindowDpiAwarenessContext", portable get_window_context, crate::frame::FirstUse::BOTH),
    row!(User32, "GetAwarenessFromDpiAwarenessContext", portable get_awareness, crate::frame::FirstUse::BOTH),
    row!(User32, "GetDpiFromDpiAwarenessContext", portable get_context_dpi, crate::frame::FirstUse::BOTH),
    row!(User32, "AreDpiAwarenessContextsEqual", portable are_equal, crate::frame::FirstUse::BOTH),
    row!(User32, "IsValidDpiAwarenessContext", portable is_valid, crate::frame::FirstUse::BOTH),
    row!(User32, "SetProcessDpiAwarenessContext", portable set_process_context, crate::frame::FirstUse::BOTH),
    row!(User32, "SetProcessDPIAware", portable set_process_aware, crate::frame::FirstUse::CALLED),
    row!(User32, "IsProcessDPIAware", portable is_process_aware, crate::frame::FirstUse::CALLED),
    row!(User32, "GetSystemDpiForProcess", portable get_process_dpi, crate::frame::FirstUse::BOTH),
    row!(User32, "EnableNonClientDpiScaling", portable enable_scaling, crate::frame::FirstUse::BOTH),
    row!(User32, "GetSystemMetricsForDpi", portable get_system_metrics_for_dpi, crate::frame::FirstUse::Metrics),
    row!(User32, "AdjustWindowRectExForDpi", portable adjust_for_dpi, crate::frame::FirstUse::Metrics),
    row!(User32, "SystemParametersInfoForDpi", portable parameters_for_dpi, crate::frame::FirstUse::Metrics),
];

/// `GetDpiForSystem()`。
///
/// # 契約
/// - 後: 96。最後のエラーは変えない @test(sake::guests dpisys::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, ()) -> Result<Reply, End>)]
const fn get_dpi_for_system(_ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(metrics::SCREEN_DPI))
}

/// `GetDpiForWindow(ウィンドウ)`。
///
/// # 契約
/// - 拒む: IsWindow の拒むもの (他のスレッドの既定の IME のウィンドウなど) は `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: 在るウィンドウ (デスクトップを含む) は 96 で最後のエラーは変えない。他は 0 と ERROR_INVALID_PARAMETER @test(sake::guests dpisys::the_default_host_matches_windows) @test(sake::guests x64dpi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn get_dpi_for_window(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    if crate::enumerate::exists(ctx, hwnd)? {
        return Ok(Reply::Return(metrics::SCREEN_DPI));
    }
    ctx.set_last_error(WinError::INVALID_PARAMETER)?;
    Ok(Reply::Return(0))
}

/// 意識の状態を借りる処理 `handler` を呼ぶ。初めてなら manifest の意識を読む。
fn aware<A>(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handler: fn(View<'_>, A) -> Result<Answer, Halt>, args: A) -> Result<Reply, End> {
    if ctx.dll().dpi.unread() {
        let declared = match sake_kernel32::manifest::manifest(&mut ctx.base())? {
            Some(found) => manifest::declared(&found.text),
            None => Ok(None),
        };
        match declared {
            Ok(declared) => ctx.dll_mut().dpi.declare(declared),
            Err(halt) => return concluded(ctx, api, Err(halt)),
        }
    }
    let thread = ctx.thread();
    let user = ctx.dll_mut();
    let view = View {
        awareness: &mut user.dpi,
        thread,
        next_window: user.next_hwnd,
        desktop: Hwnd(crate::desktop::DESKTOP),
        windows: &user.windows,
        input_windows: &user.ime_windows,
    };
    let outcome = handler(view, args);
    concluded(ctx, api, outcome)
}

fn get_thread_context(ctx: &mut Ctx<'_, '_, User>, args: ()) -> Result<Reply, End> {
    aware(ctx, "GetThreadDpiAwarenessContext", calls::get_thread, args)
}

fn set_thread_context(ctx: &mut Ctx<'_, '_, User>, args: (Handle,)) -> Result<Reply, End> {
    aware(ctx, "SetThreadDpiAwarenessContext", calls::set_thread, args)
}

fn get_window_context(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd,)) -> Result<Reply, End> {
    aware(ctx, "GetWindowDpiAwarenessContext", calls::get_window, args)
}

fn get_awareness(ctx: &mut Ctx<'_, '_, User>, args: (Handle,)) -> Result<Reply, End> {
    aware(ctx, "GetAwarenessFromDpiAwarenessContext", calls::awareness_of, args)
}

fn get_context_dpi(ctx: &mut Ctx<'_, '_, User>, args: (Handle,)) -> Result<Reply, End> {
    aware(ctx, "GetDpiFromDpiAwarenessContext", calls::dpi_of, args)
}

fn are_equal(ctx: &mut Ctx<'_, '_, User>, args: (Handle, Handle)) -> Result<Reply, End> {
    aware(ctx, "AreDpiAwarenessContextsEqual", calls::equal, args)
}

fn is_valid(ctx: &mut Ctx<'_, '_, User>, args: (Handle,)) -> Result<Reply, End> {
    aware(ctx, "IsValidDpiAwarenessContext", calls::valid, args)
}

fn set_process_context(ctx: &mut Ctx<'_, '_, User>, args: (Handle,)) -> Result<Reply, End> {
    aware(ctx, "SetProcessDpiAwarenessContext", calls::set_process, args)
}

fn set_process_aware(ctx: &mut Ctx<'_, '_, User>, args: ()) -> Result<Reply, End> {
    aware(ctx, "SetProcessDPIAware", calls::set_aware, args)
}

fn is_process_aware(ctx: &mut Ctx<'_, '_, User>, args: ()) -> Result<Reply, End> {
    aware(ctx, "IsProcessDPIAware", calls::is_aware, args)
}

fn enable_scaling(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd,)) -> Result<Reply, End> {
    aware(ctx, "EnableNonClientDpiScaling", calls::enable_scaling, args)
}

fn get_process_dpi(ctx: &mut Ctx<'_, '_, User>, (process,): (Handle,)) -> Result<Reply, End> {
    const API: &str = "GetSystemDpiForProcess";
    let known = is_process(&ctx.base(), process.0);
    let outcome = calls::system_dpi_for_process(Handles { process: known }, (process,));
    concluded(ctx, API, outcome)
}

/// GetSystemMetrics と共にする準備がまだなら済ませて、最後のエラーを 0 にする。
fn prepare(ctx: &mut Ctx<'_, '_, User>, api: &'static str) -> Result<(), End> {
    if ctx.dll_mut().local.metrics.first(api)? {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(())
}

fn get_system_metrics_for_dpi(ctx: &mut Ctx<'_, '_, User>, args: (Index, Number)) -> Result<Reply, End> {
    const API: &str = "GetSystemMetricsForDpi";
    let (index, dpi) = args;
    prepare(ctx, API)?;
    if prepared::shares_plain(dpi.0) && sizes::known_index(index.0) {
        // 準備と最後のエラーは GetSystemMetrics のもの。値は DPI の式で、古い版の実行ファイルでは違う (guest/dpimetrics40.golden)。
        crate::frame::get_system_metrics(ctx, (index,))?;
    }
    if sizes::shares_nonclient(index, dpi) {
        ctx.dll_mut().dpi.other.prepare();
    }
    let lookup = (ctx.dll().desktop.screen(), crate::frame::era(API, ctx.core())?);
    let outcome = sizes::system_metric(System { lookup, value: |(screen, era), index| crate::frame::measured_metric(screen, era, index) }, args);
    concluded(ctx, API, outcome)
}

fn adjust_for_dpi(ctx: &mut Ctx<'_, '_, User>, args: (Va, Flags, Bool32, Flags, Number)) -> Result<Reply, End> {
    const API: &str = "AdjustWindowRectExForDpi";
    prepare(ctx, API)?;
    let (process, subsystem_major) = (ctx.process(), ctx.core().subsystem_version.major);
    let (_, _, _, env) = ctx.layers();
    let outcome = sizes::adjust(Framing { subsystem_major, guest: Guest::new(env, process) }, args);
    concluded(ctx, API, outcome)
}

/// DPI `dpi` の SPI_GETNONCLIENTMETRICS が、その準備の最初の呼び出しか。画面と同じ DPI の準備は DPI を指定しない関数のもの。
fn first_nonclient(ctx: &mut Ctx<'_, '_, User>, api: &'static str, dpi: Number) -> Result<bool, End> {
    if !prepared::shares_plain(dpi.0) {
        return Ok(ctx.dll_mut().dpi.other.prepare());
    }
    let first = match ctx.dll().local.metrics.sized() {
        Once::Pending => true,
        Once::Done => false,
        Once::Unknown => return Err(unsupported(api, User32Case::FirstNonClientMetricsAfterUnmeasured)),
    };
    ctx.dll_mut().local.metrics.done(true);
    Ok(first)
}

/// `SystemParametersInfoForDpi`。DPI が 0 なら SystemParametersInfoW と同じ。
fn parameters_for_dpi(ctx: &mut Ctx<'_, '_, User>, (action, param, out, flags, dpi): (Flags, Number, Va, Flags, Number)) -> Result<Reply, End> {
    const API: &str = "SystemParametersInfoForDpi";
    let nonclient = sizes::is_nonclient(action.0);
    if dpi.0 == 0 {
        if nonclient {
            prepare(ctx, API)?;
        }
        return crate::spi::system_parameters_info_w(ctx, (action, param, out, flags));
    }
    prepare(ctx, API)?;
    let process = ctx.process();
    let (_, _, _, env) = ctx.layers();
    let wide = crate::spi::structures(Encoding::Wide);
    let templates = Templates { nonclient: wide.nonclient, icon_title: wide.icon_title_font, icon: wide.icon_metrics };
    let outcome = sizes::parameters(templates, Guest::new(env, process), (action, param, out, dpi));
    let filled = matches!(&outcome, Ok(answer) if answer.value != 0);
    let reply = concluded(ctx, API, outcome)?;
    if filled && nonclient && first_nonclient(ctx, API, dpi)? {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(reply)
}
