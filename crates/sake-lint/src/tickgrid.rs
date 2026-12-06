//! GetTickCount は時計の割り込み (15.625 ミリ秒) の格子で進め、timeGetTime のミリ秒をそのまま返さない。
//!
//! Windows 実機 (guest/tickcount.golden) の GetTickCount は起動からの割り込みの数 × 15.625 の切り捨てで、15 か 16 ずつ
//! 進み、timeBeginPeriod(1) の後も同じ。winmm/timer.rs は GetTickCount を `get_tick_count` に結び、その中で時刻を
//! `TICK_NANOS` で割る。格子は `TICK_PHASE_NANOS` だけ進め、timeGetTime より 16 以上小さくならないようにする (far)。
//!
//! 意味は試験 `sake::tickcount tickcount::the_default_host_matches_windows` が Windows 実機の結果と比べる。

use crate::accel::body;
use crate::{Repo, Report, Rule};

/// winmm の時計。
const TIMER: &str = "crates/sake/src/win/winmm/timer.rs";
/// GetTickCount の結び付け。
const BINDING: &str = "api!(\"kernel32\", \"GetTickCount\", get_tick_count, 0)";
/// 格子で割る式。
const GRID: &str = "env.kernel.now().nanos().saturating_add(TICK_PHASE_NANOS) / TICK_NANOS";

/// GetTickCount は割り込みの格子で進める。
pub fn tick_grid(repo: &Repo, report: &mut Report) {
    let timer = repo.text(TIMER);
    if !timer.contains(BINDING) {
        report.add(TIMER, 1, "GetTickCount を get_tick_count (割り込みの格子) に結んでいない (Windows 実機は 15 か 16 ずつ進む)");
    }
    if !body(timer, "get_tick_count").contains(GRID) {
        report.add(TIMER, 1, "get_tick_count が時刻を位相を足して TICK_NANOS (15.625 ミリ秒) で割っていない");
    }
}

/// 自己試験: timeGetTime と同じミリ秒を返す。
pub(crate) fn same_as_time(repo: &mut Repo) {
    repo.edit(TIMER, |text| text.replacen(BINDING, "api!(\"kernel32\", \"GetTickCount\", time_get_time, 0)", 1));
}

/// 自己試験: 位相を足さない。
pub(crate) fn no_phase(repo: &mut Repo) {
    repo.edit(TIMER, |text| text.replacen(GRID, "env.kernel.now().nanos() / TICK_NANOS", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "tick-grid",
    about: "GetTickCount は時計の割り込み (15.625 ミリ秒) の格子で進め (1 ミリ秒の位相で timeGetTime より 16 以上遅れない)、timeGetTime のミリ秒をそのまま返さない",
    check: tick_grid,
    breaks: &[same_as_time, no_phase],
};
