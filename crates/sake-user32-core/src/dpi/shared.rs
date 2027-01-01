//! GetSystemMetrics と準備を共にする、DPI を指定して寸法を聞く関数の処理。値と誤りの形は [`super::sizes`]。準備の規則は
//! [`super::prepared`]。

#[cfg(test)]
mod tests;

use sake_host::screen::Screen;
use sake_kernel32_core::encoding::Encoding;
use sake_winapi::args::{Bool32, Flags, Index, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::prepared::{OtherDpi, shares_plain};
use super::sizes::{self, Framing, System, Templates};
use crate::accesskeys::AccessKeys;
use crate::cases::User32Case;
use crate::spi::{self, Once};
use crate::sysmetrics::{self, FrameEra, MetricsOnce};

/// 関数の借りる状態。
pub struct View<'a> {
    /// GetSystemMetrics と共にする準備。
    pub once: &'a mut MetricsOnce,
    /// 画面と違う DPI の SPI_GETNONCLIENTMETRICS の準備。
    pub other: &'a mut OtherDpi,
    /// キー操作の補助の設定。
    pub access: &'a mut AccessKeys,
    /// 画面。
    pub screen: Screen,
    /// 実行ファイルの枠の太さの決まり方 (4.0 より古い版は扱わない)。
    pub era: Result<FrameEra, User32Case>,
    /// 実行ファイルの求める Windows の版の大きい番号。
    pub subsystem_major: u16,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// GetSystemMetrics と共にする準備がまだなら済ませて、最後のエラー 0 を返す。
fn prepare(once: &mut MetricsOnce) -> Result<Option<WinError>, Halt> {
    let first = once.first().map_err(|case| Halt::Refused(case.into()))?;
    Ok(first.then_some(WinError::SUCCESS))
}

/// 答えに最後のエラーの指定が無ければ、`before` のものにする。
fn after(before: Option<WinError>, answer: Answer) -> Answer {
    Answer { error: answer.error.or(before), ..answer }
}

/// `GetSystemMetricsForDpi(番号, DPI)`。
///
/// # Errors
///
/// 測っていない DPI か番号。
///
/// # 契約
/// - 後: 画面の DPI の知っている番号なら GetSystemMetrics の準備と最後のエラーを先に済ませ、値は DPI の式 (guest/dpimetrics40.golden) @test(the_plain_preparation_is_done_once_by_either_function) @test(sake::guests dpimetrics::the_default_host_matches_windows)
pub fn get_system_metrics_for_dpi(view: View<'_>, args: (Index, Number)) -> Result<Answer, Halt> {
    let (index, dpi) = args;
    let mut error = prepare(view.once)?;
    let screen = view.screen.size();
    let screen = sake_geom::Size { width: screen.0, height: screen.1 };
    if shares_plain(dpi.0) && sizes::known_index(index.0) {
        let plain = sysmetrics::get_system_metrics(sysmetrics::View { once: view.once, screen, era: view.era }, (index,))?;
        error = plain.error.or(error);
    }
    if sizes::shares_nonclient(index, dpi) {
        view.other.prepare();
    }
    let era = view.era.map_err(|case| Halt::Refused(case.into()))?;
    let answer = sizes::system_metric(System { lookup: (screen, era), value: |(screen, era), index| sysmetrics::measured_metric(screen, era, index) }, args)?;
    Ok(after(error, answer))
}

/// `AdjustWindowRectExForDpi(RECT, 様式, メニューの有無, 拡張の様式, DPI)`。
///
/// # Errors
///
/// 読み書きできない番地か、測っていない DPI か様式か版。
///
/// # 契約
/// - 後: GetSystemMetrics と共にする準備を先に済ませ、[`sizes::adjust`] @test(the_plain_preparation_is_done_once_by_either_function) @test(sake::guests dpimetrics::the_default_host_matches_windows)
pub fn adjust_window_rect_ex_for_dpi(view: View<'_>, args: (Va, Flags, Bool32, Flags, Number)) -> Result<Answer, Halt> {
    let error = prepare(view.once)?;
    let answer = sizes::adjust(Framing { subsystem_major: view.subsystem_major, guest: view.guest }, args)?;
    Ok(after(error, answer))
}

/// DPI `dpi` の SPI_GETNONCLIENTMETRICS が、その準備の最初の呼び出しか。画面と同じ DPI の準備は DPI を指定しない関数のもの。
fn first_nonclient(once: &mut MetricsOnce, other: &mut OtherDpi, dpi: Number) -> Result<bool, Halt> {
    if !shares_plain(dpi.0) {
        return Ok(other.prepare());
    }
    let first = match once.sized() {
        Once::Pending => true,
        Once::Done => false,
        Once::Unknown => return Err(Halt::Refused(User32Case::FirstNonClientMetricsAfterUnmeasured.into())),
    };
    once.done(true);
    Ok(first)
}

/// `SystemParametersInfoForDpi`。DPI が 0 なら SystemParametersInfoW と同じ。
///
/// # Errors
///
/// 読み書きできない番地か、測っていない DPI か大きさか操作。
///
/// # 契約
/// - 後: DPI が 0 なら SystemParametersInfoW。他は準備を済ませ、書けた SPI_GETNONCLIENTMETRICS の最初の呼び出しは最後のエラーを 0 にする @test(the_plain_preparation_is_done_once_by_either_function) @test(sake::guests dpiafter9::the_default_host_matches_windows)
pub fn system_parameters_info_for_dpi(view: View<'_>, (action, param, out, flags, dpi): (Flags, Number, Va, Flags, Number)) -> Result<Answer, Halt> {
    let nonclient = sizes::is_nonclient(action.0);
    if dpi.0 == 0 {
        let error = if nonclient { prepare(view.once)? } else { None };
        let borders = view.era.map(FrameEra::border_form);
        let plain = spi::View { once: view.once, access: view.access, screen: view.screen, borders, guest: view.guest };
        let answer = spi::system_parameters_info_w(plain, (action, param, out, flags))?;
        return Ok(after(error, answer));
    }
    let error = prepare(view.once)?;
    let wide = spi::structures(Encoding::Wide);
    let templates = Templates { nonclient: wide.nonclient, icon_title: wide.icon_title_font, icon: wide.icon_metrics };
    let answer = sizes::parameters(templates, view.guest, (action, param, out, dpi))?;
    let mut answer = after(error, answer);
    if answer.value != 0 && nonclient && first_nonclient(view.once, view.other, dpi)? {
        answer.error = Some(WinError::SUCCESS);
    }
    Ok(answer)
}
