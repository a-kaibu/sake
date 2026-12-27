//! GetSystemMetrics と、プロセスで一度だけの準備 ([`MetricsOnce`])。
//!
//! 番号ごとの値と最後のエラーは [`MEASURED_METRICS`]、最初の呼び出しの番号ごとの準備は guest/oncemetricall.golden の表を引く。

use sake_save::Save;
use sake::win::args::Index;
use super::{FIRST_LEAVES, FIRST_PREPARES, MEASURED_METRICS, ONCE_CLEAN, ONCE_TRIGGERS, VARYING_METRICS, on_screen};
use sake_user32_core::screen::Metric;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use super::FrameEra;
use sake::run::Screen;

/// プロセスで一度だけ起きる、最後のエラーを 0 にする準備の状態 (Windows 実機: プロセスで最初の GetSystemMetrics と、
/// プロセスで最初の [`ONCE_TRIGGERS`] の番号 (SM_CXSIZE など) が 0 にする。スレッドごとではない)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Once {
    /// まだ起きていない (前に呼んだ user32 の関数は、測った前置き [`FirstUse::Prefix`] の測った関数 だけ)。
    #[default]
    Pending,
    /// 起きた。
    Done,
    /// まだ起きていないが、測っていない user32 の関数を先に呼んだ (それが準備を済ませたかは測っていない)。
    Unknown,
}

/// GetSystemMetrics だけで使える LoadStringW の観測を、共有する呼出しの状態と区別する。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
enum History {
    #[default]
    #[save(1)]
    Pending,
    #[save(2)]
    SharedPending,
    #[save(3)]
    WidePending,
    #[save(4)]
    Done,
    #[save(5)]
    Unknown,
}

impl History {
    /// 未処理の実測の準備か。
    const fn awaiting(self) -> bool {
        matches!(self, Self::Pending | Self::SharedPending | Self::WidePending)
    }

    /// 空の前置きなら W 限定の未処理、共有の前置きと混じれば不明。済みと不明は変えない。
    const fn after_wide(self) -> Self {
        match self {
            Self::Pending => Self::WidePending,
            Self::SharedPending => Self::Unknown,
            Self::WidePending | Self::Done | Self::Unknown => self,
        }
    }

    /// 未処理なら共有の前置き、W と混じれば不明。済みと不明は変えない。
    const fn after_shared_prefix(self) -> Self {
        match self {
            Self::Pending => Self::SharedPending,
            Self::WidePending => Self::Unknown,
            Self::SharedPending | Self::Done | Self::Unknown => self,
        }
    }

    /// 未処理なら不明。済みと不明は変えない。
    const fn unmeasured(self) -> Self {
        if self.awaiting() { Self::Unknown } else { self }
    }

    /// 測った前置きなら [`History::after_shared_prefix`]、測っていなければ [`History::unmeasured`]。
    const fn after_prefix(self, measured: Measured) -> Self {
        match measured {
            Measured::Yes => self.after_shared_prefix(),
            Measured::No => self.unmeasured(),
        }
    }

    /// 共有 API から見た準備。W 限定の観測は不明。
    const fn for_shared_api(self) -> Once {
        match self {
            Self::Pending | Self::SharedPending => Once::Pending,
            Self::Done => Once::Done,
            Self::WidePending | Self::Unknown => Once::Unknown,
        }
    }
}

/// user32 の関数を前に呼んだことが、プロセスで一度だけの準備 ([`MetricsOnce`]) の
/// 観測をどう変えるか。表の行が持ち、関数の名前を比べない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstUse {
    /// GetSystemMetrics: 準備そのもの (呼んだ後の状態は自分で決める)。
    Metrics,
    /// SystemParametersInfoA: GetSystemMetrics と準備を共にする (guest/spifirst.c)。
    SharesMetrics,
    /// LoadStringW: GetSystemMetrics だけで使える観測 (guest/metricwide)。
    WideString,
    /// 他の user32 の関数。前に呼んでも最初の GetSystemMetrics (`called`) と最初の SM_CXSIZE (`sized`) が
    /// 最後のエラーを 0 にすることを測ったかどうか。
    Prefix {
        /// 最初の GetSystemMetrics の前置きとして測った (guest/metricfirst.c など)。
        called: Measured,
        /// 最初の SM_CXSIZE・SPI_GETNONCLIENTMETRICS の前置きとして測った (guest/spi.c・spikrkr.c)。
        sized: Measured,
    },
}

/// 前置きとして Windows 実機で測ったか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measured {
    /// 測った。
    Yes,
    /// 測っていない (先に呼ぶと準備の状態が分からなくなる)。
    No,
}

impl FirstUse {
    /// 測っていない user32 の関数 (表の行の既定)。
    pub const UNMEASURED: FirstUse = FirstUse::Prefix { called: Measured::No, sized: Measured::No };
    /// 最初の GetSystemMetrics の前置きとしてだけ測った。
    pub const CALLED: FirstUse = FirstUse::Prefix { called: Measured::Yes, sized: Measured::No };
    /// 最初の SM_CXSIZE の前置きとしてだけ測った。
    pub const SIZED: FirstUse = FirstUse::Prefix { called: Measured::No, sized: Measured::Yes };
    /// 両方の前置きとして測った。
    pub const BOTH: FirstUse = FirstUse::Prefix { called: Measured::Yes, sized: Measured::Yes };
}

/// GetSystemMetrics の、プロセスで一度だけの準備。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct MetricsOnce {
    /// プロセスで最初の GetSystemMetrics。
    #[save(1)]
    called: History,
    /// プロセスで最初の [`ONCE_TRIGGERS`] の番号。
    #[save(2)]
    sized: History,
    /// プロセスで最初のダイアログの、最後のエラーを 0 にする準備が済んだか。
    #[save(3)]
    dialog: bool,
}

/// GetSystemMetrics の一般の準備を先に済ませる実測の番号 (guest/metrics.c)。
pub(super) const SM_CXSCREEN: i32 = 0;
/// 題名と幅の要求番号。生成表の SM_CYCAPTION は番号ではなく実測した高さ。
const CAPTION_INDEX: i32 = 4;
const SM_CXSIZE: i32 = 0x1E;

/// 番号が、一度だけの準備 ([`ONCE_TRIGGERS`]) を共にするか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Trigger,
    Clean,
    Unknown,
}

/// # 契約
/// - 後: [`ONCE_TRIGGERS`] にあれば `Trigger`、[`ONCE_CLEAN`] の続きにあれば `Clean`、他は `Unknown` @test(the_metricfirst_scenario_translated_matches_windows)
fn role(index: i32) -> Role {
    if ONCE_TRIGGERS.contains(&index) {
        return Role::Trigger;
    }
    if ONCE_CLEAN.iter().any(|&(first, last)| first <= index && index <= last) {
        return Role::Clean;
    }
    Role::Unknown
}

impl MetricsOnce {
    /// user32 の関数を呼ぶ前に、その行の [`FirstUse`] で、まだ起きていない準備の観測を進める。測っていない関数の後なら
    /// `Unknown` にする。
    ///
    /// 測った前置き: 最初の GetSystemMetrics は guest/metricfirst.c (吉里吉里2 と同じ) と createerr.c・oncemenu.c・
    /// onceinfo.c・oncemisc.c・oncesetitem.c・onceinput.c・oncedraw.c・oncepeek.c・iconerr.c・iconfirst.c、
    /// 準備を共にする AdjustWindowRect・AdjustWindowRectEx・CreateWindowExA は onceadjust.c・onceadjustex.c・
    /// oncemetrics.c・oncepopup.c・frame.c。最初の SM_CXSIZE は guest/spi.c と spikrkr.c。
    ///
    /// # 契約
    /// - 後: GetSystemMetrics なら変えない。SystemParametersInfoA は準備を共にする前置き。LoadStringW は未処理の準備を GetSystemMetrics 限定の観測に移す。他の関数は、測った前置きでなければ未処理の準備を不明にする @test(the_metricfirst_scenario_translated_matches_windows) @test(sake::metricwide observed_metric_transitions_match_windows)
    pub const fn saw(&mut self, first_use: FirstUse) {
        if !self.called.awaiting() && !self.sized.awaiting() {
            return;
        }
        match first_use {
            FirstUse::Metrics => {}
            FirstUse::SharesMetrics => {
                self.called = self.called.after_shared_prefix();
                self.sized = self.sized.after_shared_prefix();
            }
            FirstUse::WideString => {
                // 実測の範囲は正の容量で戻る呼出し (全文・切詰め・空欄・ない塊)。
                // それ以外は LoadStringW の処理で End になり、後続のゲスト呼出しに進まない。
                self.called = self.called.after_wide();
                self.sized = self.sized.after_wide();
            }
            FirstUse::Prefix { called, sized } => {
                self.called = History::after_prefix(self.called, called);
                self.sized = History::after_prefix(self.sized, sized);
            }
        }
    }

    /// プロセスで最初の呼び出しの準備の状態。
    ///
    /// # 契約
    /// - 後: その状態 @test(the_spifirst_scenario_translated_matches_windows)
    #[must_use]
    pub const fn called(&self) -> Once {
        self.called.for_shared_api()
    }

    /// 最初の SM_CXSIZE と SPI_GETNONCLIENTMETRICS の準備の状態。
    ///
    /// # 契約
    /// - 後: その状態 @test(the_spifirst_scenario_translated_matches_windows)
    #[must_use]
    pub const fn sized(&self) -> Once {
        self.sized.for_shared_api()
    }

    /// プロセスで最初の GetSystemMetrics の準備を共にする関数 (AdjustWindowRect・AdjustWindowRectEx・CreateWindowExA) の `api` が、まだなら準備を済ませる。
    ///
    /// # 契約
    /// - 拒む: 準備の状態が分からない (測っていない user32 の関数の後) なら `api` の `End`
    /// - 後: まだなら `Done` にして真 (呼び手が最後のエラーを 0 にする)、済んでいれば偽 @test(sake::guests onceadjust::the_default_host_matches_windows) @test(sake::guests oncemetrics::the_default_host_matches_windows)
    /// - 失敗: 何も変えない @test(sake::guests onceadjust::the_default_host_matches_windows)
    pub fn first(&mut self, api: &'static str) -> Result<bool, End> {
        match self.called() {
            Once::Pending => {
                self.called = History::Done;
                Ok(true)
            }
            Once::Done => Ok(false),
            Once::Unknown => Err(unsupported(api, User32Case::FirstSharedMetricsCall)),
        }
    }

    /// 準備を済ませる (`sized` なら最初の SM_CXSIZE の準備も)。
    ///
    /// # 契約
    /// - 後: プロセスで最初の呼び出しの準備を `Done` にし、`sized` なら最初の SM_CXSIZE の準備も `Done` にする @test(the_spifirst_scenario_translated_matches_windows)
    pub const fn done(&mut self, sized: bool) {
        self.called = History::Done;
        if sized {
            self.sized = History::Done;
        }
    }

    /// 最初の SM_CXSCREEN は一般の準備だけを済ませる。W の後の SM_CYCAPTION は幅の観測を残す。
    #[flux_rs::spec(fn(&mut Self, i32, bool, bool))]
    fn finish_metric(&mut self, index: i32, called: bool, sized: bool) {
        if !called && !sized && self.called.awaiting() {
            return;
        }
        let seed = self.called == History::Pending && index == SM_CXSCREEN;
        let caption_after_wide = self.sized == History::WidePending && index == CAPTION_INDEX;
        if !sized && !seed && !caption_after_wide {
            self.sized = self.sized.after_shared_prefix();
        }
        self.done(sized);
    }
}

/// 画面 `screen` と決まり方 `era` での GetSystemMetrics の番号 `index` の値。実行ごとに変わる番号と測っていない番号は `None`。
///
/// # 契約
/// - 後: GetSystemMetrics の答える値 @test(sake::guests dpimetrics::the_default_host_matches_windows)
pub(crate) fn measured_metric(screen: Screen, era: FrameEra, index: u32) -> Option<u32> {
    let index = i32::try_from(index).ok()?;
    let found = MEASURED_METRICS.partition_point(|metric| metric.last < index);
    let metric = MEASURED_METRICS.get(found).copied().filter(|metric| metric.first <= index && !VARYING_METRICS.contains(&index))?;
    Some(on_screen(screen, Metric { index, value: era.metric(Metric { index, value: metric.value }) }).cast_unsigned())
}

/// # 契約
/// - 拒む: 測った範囲の外の番号、プロセスで最初の呼び出しが測っていない番号か測っていない user32 の関数の後、一度だけの準備がまだなのに準備を共にするか測っていない番号は `End`
/// - 後: 測った値を返す ([`FrameEra::metric`] の番号は実行ファイルの版で変わる)。最後のエラーはプロセスで最初の呼び出しとプロセスで最初の SM_CXSIZE (と準備を共にする番号) なら 0、他は番号の測った通り (多くは変えない、0x61-0x17FF・0x1801-0x1FFF・0x2007-0x2710・-0x100 から -1 は ERROR_INVALID_PARAMETER、SM_MEDIACENTER は ERROR_FILE_NOT_FOUND) @test(the_metrics_scenario_translated_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Index,)) -> Result<Reply, End>)]
pub(super) fn get_system_metrics(ctx: &mut Ctx<'_, '_, User>, (index,): (Index,)) -> Result<Reply, End> {
    const API: &str = "GetSystemMetrics";
    let index = index.0.cast_signed();
    let found = MEASURED_METRICS.partition_point(|metric| metric.last < index);
    if VARYING_METRICS.contains(&index) {
        return Err(unsupported(API, User32Case::VaryingIndex));
    }
    let Some(metric) = MEASURED_METRICS.get(found).copied().filter(|metric| metric.first <= index) else {
        return Err(unsupported(API, User32Case::IndexOutsideMeasured));
    };
    let value = on_screen(ctx.dll().desktop.screen(), Metric { index, value: super::era(API, ctx.core())?.metric(Metric { index, value: metric.value }) }).cast_unsigned();
    let (called, sized) = metric_preparation(ctx.dll().local.metrics, index, role(index))?;
    let error = match (called || sized, metric.error) {
        (true, None | Some(WinError::SUCCESS)) => Some(WinError::SUCCESS),
        (_, error) => error,
    };
    ctx.dll_mut().local.metrics.finish_metric(index, called, sized);
    match error {
        Some(error) => ctx.fail(error, value),
        None => Ok(Reply::Return(value)),
    }
}

/// プロセスで最初の呼び出しの番号が、一般の準備を済ませるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FirstCall {
    /// 済ませる (最後のエラーは 0。番号が自分のエラーを持てばそのエラー)。
    Prepares,
    /// 済ませずに残す (番号の答えだけを返す)。
    Leaves,
    /// 測っていない番号。
    Unmeasured,
}

/// 番号 `index` のプロセスで最初の呼び出し (guest/oncemetricall.golden)。
///
/// # 契約
/// - 後: [`FIRST_PREPARES`] にあれば `Prepares`、[`FIRST_LEAVES`] (0x5A と SM_SHUTTINGDOWN) にあれば `Leaves`、他は `Unmeasured` @test(sake::guests oncemetricall::the_default_host_matches_windows)
fn first_call(index: i32) -> FirstCall {
    let within = |spans: &[(i32, i32)]| spans.iter().any(|&(first, last)| first <= index && index <= last);
    if within(&FIRST_PREPARES) {
        FirstCall::Prepares
    } else if within(&FIRST_LEAVES) {
        FirstCall::Leaves
    } else {
        FirstCall::Unmeasured
    }
}

/// 二つの準備のうち、この GetSystemMetrics が消費するもの。W 経由では実測した番号だけ。
///
/// # 契約
/// - 前: role は index の測った幅の準備の役割
/// - 拒む: 未測定の番号、履歴、一度だけの準備は End
/// - 後: 一般の準備と幅の準備を消費するか。状態を変えない @test(sake::metricwide observed_metric_transitions_match_windows)
fn metric_preparation(once: MetricsOnce, index: i32, role: Role) -> Result<(bool, bool), End> {
    const API: &str = "GetSystemMetrics";
    let called = match once.called {
        // W 経由では題名だけを測った。
        History::WidePending if index == CAPTION_INDEX => true,
        History::Pending | History::SharedPending => match first_call(index) {
            FirstCall::Prepares => true,
            FirstCall::Leaves => false,
            FirstCall::Unmeasured => return Err(unsupported(API, User32Case::FirstCallUnmeasuredIndex)),
        },
        History::WidePending | History::Unknown => return Err(unsupported(API, User32Case::FirstCallAfterUnmeasured)),
        History::Done => false,
    };
    let sized = match (once.sized, role) {
        (History::Pending | History::SharedPending, Role::Trigger) => true,
        (History::WidePending, Role::Trigger) if index == SM_CXSIZE => true,
        (History::Done, _) | (_, Role::Clean) => false,
        (_, Role::Unknown) => return Err(unsupported(API, User32Case::SharedSetupOrUnmeasured)),
        (History::WidePending | History::Unknown, Role::Trigger) => return Err(unsupported(API, User32Case::SharedSetupIndexAfterUnmeasured)),
    };
    Ok((called, sized))
}

pub mod dialog;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
