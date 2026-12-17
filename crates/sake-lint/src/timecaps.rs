//! timeGetDevCaps の分解能の範囲は timeBeginPeriod が受ける範囲と同じ定数から書き、TIMECAPS より小さい入れ物には書かない。
//!
//! Windows 実機 (guest/timecaps.golden) は wPeriodMin 1・wPeriodMax 1000000 を書き、timeBeginPeriod はその範囲の外に
//! TIMERR_NOCANDO を返す (guest/mmtimer.golden)。二つを別の数で書くと片方だけが変わりうるので、winmm/timer.rs の
//! time_get_dev_caps は `PERIOD_MIN`・`PERIOD_MAX` を書き、大きさを `TIMECAPS_LEN` と比べる。
//!
//! 意味は試験 `sake::timecaps timecaps::the_default_host_matches_windows` が Windows 実機の結果と比べる。

use crate::accel::body;
use crate::{Repo, Report, Rule};

/// winmm の時計。
const TIMER: &str = "crates/sake/src/win/winmm/timer.rs";
/// 書く範囲。
const RANGE: &str = "[PERIOD_MIN, PERIOD_MAX]";
/// 小さい入れ物を断る比べ。
const SMALL: &str = "size < TIMECAPS_LEN";

/// timeGetDevCaps は timeBeginPeriod と同じ範囲の定数を書き、小さい入れ物には書かない。
pub fn timecaps_range(repo: &Repo, report: &mut Report) {
    let caps = body(repo.text(TIMER), "time_get_dev_caps");
    if !caps.contains(RANGE) {
        report.add(TIMER, 1, "time_get_dev_caps が timeBeginPeriod と同じ範囲の定数 (PERIOD_MIN・PERIOD_MAX) を書いていない");
    }
    if !caps.contains(SMALL) {
        report.add(TIMER, 1, "time_get_dev_caps が TIMECAPS より小さい入れ物を断っていない (Windows 実機は何も書かずに TIMERR_NOCANDO)");
    }
}

/// 自己試験: 範囲を別の数で書く。
pub(crate) fn literal_range(repo: &mut Repo) {
    repo.edit(TIMER, |text| text.replacen(RANGE, "[1u32, 1000]", 1));
}

/// 自己試験: 小さい入れ物にも書く。
pub(crate) fn small_written(repo: &mut Repo) {
    repo.edit(TIMER, |text| text.replacen(SMALL, "size < 1", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "timecaps-range",
    kind: crate::Kind::Pin,
    about: "timeGetDevCaps は timeBeginPeriod と同じ範囲の定数を書き、TIMECAPS より小さい入れ物には書かない",
    check: timecaps_range,
    breaks: &[literal_range, small_written],
};
