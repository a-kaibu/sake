//! GetTickCount は時計の割り込み (15.625 ミリ秒) の格子で進め、timeGetTime のミリ秒をそのまま返さない。
//!
//! Windows 実機 (guest/tickcount.golden) の GetTickCount は起動からの割り込みの数 × 15.625 の切り捨てで、15 か 16 ずつ
//! 進み、timeBeginPeriod(1) の後も同じ。winmm/timer.rs は GetTickCount を `get_tick_count` に結び、その中で時刻を
//! 共通の関数 `tick_count_millis` で `TICK_NANOS` で割る。GetTickCount64 も同じ格子を使う。
//!
//! 意味は試験 `sake::tickcount tickcount::the_default_host_matches_windows` が Windows 実機の結果と比べる。

use crate::pinned::body;
use crate::{Repo, Report, Rule};

/// winmm の時計。
const TIMER: &str = "crates/sake/src/win/winmm/timer.rs";
/// GetTickCount の結び付け。
const BINDING: &str = "api!(\"kernel32\", \"GetTickCount\", get_tick_count, 0)";
/// 格子で割る式。
const GRID: &str = "now.nanos().saturating_add(TICK_PHASE_NANOS) / TICK_NANOS";
/// 証明したミリ秒への切り捨て。
const SCALE: &str = "ticks.wrapping_mul(EIGHT_TICKS_MILLIS) / 8";
/// 64 ビットの GetTickCount64 の結び付け。
const WIDE_BINDING: &str = "api!(\"kernel32\", \"GetTickCount64\", get_tick_count64, 0)";
/// 二つの API が共有する単調時計の式。
const SOURCE: &str = "tick_count_millis(env.kernel.now())";

/// GetTickCount は割り込みの格子で進める。
pub fn tick_grid(repo: &Repo, report: &mut Report) {
    let timer = repo.text(TIMER);
    if !timer.contains(BINDING) {
        report.add(TIMER, 1, "GetTickCount を get_tick_count (割り込みの格子) に結んでいない (Windows 実機は 15 か 16 ずつ進む)");
    }
    if !timer.contains(WIDE_BINDING) || !body(timer, "get_tick_count64").contains(SOURCE) {
        report.add(TIMER, 1, "GetTickCount64 を共通の格子に結んでいない");
    }
    let grid = body(timer, "tick_count_millis");
    if !body(timer, "get_tick_count").contains(SOURCE) || !grid.contains(GRID) || !grid.contains(SCALE) {
        report.add(TIMER, 1, "GetTickCount と GetTickCount64 の共通の時計が証明した格子とミリ秒への切り捨てを使っていない");
    }
}

/// 自己試験: timeGetTime と同じミリ秒を返す。
pub(crate) fn same_as_time(repo: &mut Repo) {
    repo.edit(TIMER, |text| text.replacen(BINDING, "api!(\"kernel32\", \"GetTickCount\", time_get_time, 0)", 1));
}

/// 自己試験: 位相を足さない。
pub(crate) fn no_phase(repo: &mut Repo) {
    repo.edit(TIMER, |text| text.replacen(GRID, "now.nanos() / TICK_NANOS", 1));
}

/// 自己試験: 64 ビット API に 32 ビットの答えをつなぐ。
pub(crate) fn wrong_wide(repo: &mut Repo) {
    repo.edit(TIMER, |text| text.replacen(WIDE_BINDING, &WIDE_BINDING.replace("get_tick_count64", "get_tick_count"), 1));
}

/// 自己試験: 拡大したままミリ秒に切り捨てない。
pub(crate) fn wrong_scale(repo: &mut Repo) {
    repo.edit(TIMER, |text| text.replacen(SCALE, "ticks.wrapping_mul(EIGHT_TICKS_MILLIS)", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "tick-grid",
    kind: crate::Kind::Pin,
    about: "GetTickCount は時計の割り込み (15.625 ミリ秒) の格子で進め (1 ミリ秒の位相で timeGetTime より 16 以上遅れない)、timeGetTime のミリ秒をそのまま返さない",
    check: tick_grid,
    breaks: &[same_as_time, no_phase, wrong_wide, wrong_scale],
};
