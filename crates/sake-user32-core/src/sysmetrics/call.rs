//! `GetSystemMetrics` の処理。

#[cfg(test)]
mod tests;

use sake_geom::Size;
use sake_winapi::args::Index;
use sake_winapi::step::{Answer, Halt};

use super::once::{MetricsOnce, metric_preparation, role};
use super::{FrameEra, MEASURED_METRICS, VARYING_METRICS};
use crate::cases::User32Case;
use crate::screen::{self, Metric};
use sake_winapi::error::WinError;

/// `GetSystemMetrics` の借りる状態。
pub struct View<'a> {
    /// プロセスで一度だけの準備。
    pub once: &'a mut MetricsOnce,
    /// 画面の大きさ。
    pub screen: Size<i32>,
    /// 実行ファイルの枠の太さの決まり方 (4.0 より古い版は扱わない)。
    pub era: Result<FrameEra, User32Case>,
}

/// 画面 `screen` と決まり方 `era` での GetSystemMetrics の番号 `index` の値。実行ごとに変わる番号と測っていない番号は `None`。
///
/// # 契約
/// - 後: GetSystemMetrics の答える値 @test(the_measured_value_is_the_answered_one) @test(sake::guests dpimetrics::the_default_host_matches_windows)
#[must_use]
pub fn measured_metric(screen: Size<i32>, era: FrameEra, index: u32) -> Option<u32> {
    let index = i32::try_from(index).ok()?;
    let found = MEASURED_METRICS.partition_point(|metric| metric.last < index);
    let metric = MEASURED_METRICS.get(found).copied().filter(|metric| metric.first <= index && !VARYING_METRICS.contains(&index))?;
    Some(screen::on_screen(screen, Metric { index, value: era.metric(Metric { index, value: metric.value }) }).cast_unsigned())
}

/// `GetSystemMetrics(番号)`。
///
/// # Errors
///
/// 測っていない番号か、最初の呼び出しを測っていない順。
///
/// # 契約
/// - 拒む: 測った範囲の外の番号、プロセスで最初の呼び出しが測っていない番号か測っていない user32 の関数の後、一度だけの準備がまだなのに準備を共にするか測っていない番号は扱わない使い方 @test(the_first_call_is_consumed_once)
/// - 後: 測った値を返す ([`FrameEra::metric`] の番号は実行ファイルの版で変わる)。最後のエラーはプロセスで最初の呼び出しとプロセスで最初の SM_CXSIZE (と準備を共にする番号) なら 0、他は番号の測った通り (多くは変えない、0x61-0x17FF・0x1801-0x1FFF・0x2007-0x2710・-0x100 から -1 は ERROR_INVALID_PARAMETER、SM_MEDIACENTER は ERROR_FILE_NOT_FOUND) @test(the_first_call_is_consumed_once) @test(sake::translated guest::metrics::the_translated_run_matches_windows)
pub fn get_system_metrics(view: View<'_>, (index,): (Index,)) -> Result<Answer, Halt> {
    let refused = |case: User32Case| Halt::Refused(case.into());
    let index = index.0.cast_signed();
    let found = MEASURED_METRICS.partition_point(|metric| metric.last < index);
    if VARYING_METRICS.contains(&index) {
        return Err(refused(User32Case::VaryingIndex));
    }
    let Some(metric) = MEASURED_METRICS.get(found).copied().filter(|metric| metric.first <= index) else {
        return Err(refused(User32Case::IndexOutsideMeasured));
    };
    let era = view.era.map_err(refused)?;
    let value = screen::on_screen(view.screen, Metric { index, value: era.metric(Metric { index, value: metric.value }) }).cast_unsigned();
    let (called, sized) = metric_preparation(*view.once, index, role(index)).map_err(refused)?;
    let error = match (called || sized, metric.error) {
        (true, None | Some(WinError::SUCCESS)) => Some(WinError::SUCCESS),
        (_, error) => error,
    };
    view.once.finish_metric(index, called, sized);
    Ok(match error {
        Some(error) => Answer::fail(error, value),
        None => Answer::new(value),
    })
}
