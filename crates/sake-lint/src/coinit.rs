//! COM の初期化の回数はスレッドごとに数える (CoInitialize・CoUninitialize は呼んだスレッドの回数だけを変える)。
//!
//! Windows 実機 (guest/coinit.golden) は初めての CoInitialize で S_OK と最後のエラー 0、二度目から S_FALSE、最後の
//! CoUninitialize で ERROR_MOD_NOT_FOUND を書く。回数をプロセスで一つにすると、別のスレッドの初めての CoInitialize が
//! S_FALSE になる。win/ole32.rs の回数の表は `ThreadId` を鍵にし、引く・書く・消すのはどれも呼んだスレッド (`at.thread`)。
//!
//! 意味は試験 `sake::coinit coinit::the_default_host_matches_windows` が Windows 実機の結果と比べる。

use crate::{Repo, Report, Rule};

/// COM の初期化の実装。
const OLE32: &str = "crates/sake/src/win/ole32.rs";
/// スレッドごとの回数の表。
const TABLE: &str = "counts: BTreeMap<ThreadId, u32>,";

/// COM の初期化の回数はスレッドごとの表で、呼んだスレッドの欄だけを使う。
pub fn co_init_per_thread(repo: &Repo, report: &mut Report) {
    let text = repo.text(OLE32);
    if !text.contains(TABLE) {
        report.add(OLE32, 1, "COM の初期化の回数をスレッドごとの表 (ThreadId を鍵) で数えていない");
    }
    for (index, line) in text.lines().enumerate() {
        for method in [".counts.get(", ".counts.insert(", ".counts.remove("] {
            if let Some(start) = line.find(method)
                && !line.get(start.saturating_add(method.len())..).is_some_and(|rest| rest.starts_with("&at.thread") || rest.starts_with("at.thread"))
            {
                report.add(OLE32, index.saturating_add(1), "COM の初期化の回数を呼んだスレッド (at.thread) でない鍵で引いている");
            }
        }
    }
}

/// 自己試験: プロセスで一つの回数にする。
pub(crate) fn process_count(repo: &mut Repo) {
    repo.edit(OLE32, |text| {
        text.replacen(TABLE, "counts: BTreeMap<(), u32>,", 1)
            .replace(".counts.get(&at.thread)", ".counts.get(&())")
            .replace(".counts.insert(at.thread,", ".counts.insert((),")
            .replace(".counts.remove(&at.thread)", ".counts.remove(&())")
    });
}

/// 自己試験: 別の鍵で引く。
pub(crate) fn other_thread(repo: &mut Repo) {
    repo.edit(OLE32, |text| text.replacen(".counts.get(&at.thread)", ".counts.get(win.threads.keys().next().unwrap_or(&at.thread))", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "co-init-per-thread",
    about: "COM の初期化の回数は ThreadId を鍵にした表で数え、呼んだスレッドの欄だけを引き書きする",
    check: co_init_per_thread,
    breaks: &[process_count, other_thread],
};
