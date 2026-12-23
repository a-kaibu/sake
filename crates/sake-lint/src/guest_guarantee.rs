//! 規則 `guest-guarantee`: SetThreadStackGuarantee でスタックの保証を増やすゲストは、増やしたスレッド (`entry`) からプロセスを終えない。
//!
//! 保証を上限の近くまで増やしたスレッドは使えるスタックがほとんど残らず、ExitProcess の中の深い呼び出しが STATUS_STACK_OVERFLOW で落ちる
//! (procthr は出力が全て一致したまま、終了コードだけが CI の Windows で違った)。

use crate::{Repo, Report, Rule};

/// 保証を増やす呼び出し。
const RAISES: &str = "SetThreadStackGuarantee(&";

/// 成功の終わり方。
const LEAVES: &str = "ExitProcess(42);";

/// `entry` の中で成功として終わる行の番号 (0 始まり)。
fn left_from_entry(text: &str) -> Option<usize> {
    let mut inside = false;
    for (at, line) in text.lines().enumerate() {
        if line.starts_with("void entry(void)") {
            inside = true;
        } else if line.starts_with('}') {
            inside = false;
        } else if inside && line.contains(LEAVES) {
            return Some(at);
        }
    }
    None
}

/// 保証を増やすゲストは、別のスレッドから終える。
pub(crate) fn guest_guarantee(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("guest/", ".c").filter(|(_, text)| text.contains(RAISES)) {
        if let Some(at) = left_from_entry(text) {
            report.add(path, at.saturating_add(1), "スタックの保証を増やしたスレッドから ExitProcess を呼ぶと、残りのスタックがあふれて終了コードが変わる: 新しいスレッドで ExitProcess(42) を呼ぶ");
        }
    }
}

/// 規則と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "guest-guarantee",
    kind: crate::Kind::Structure,
    about: "SetThreadStackGuarantee で保証を増やすゲストは、entry のスレッドでなく新しいスレッドから ExitProcess(42) で終わる",
    check: guest_guarantee,
    breaks: &[|repo| repo.edit("guest/procthr.c", |text| text.replace("ExitProcess(41);", LEAVES))],
};
