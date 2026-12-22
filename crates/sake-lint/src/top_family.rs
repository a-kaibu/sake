//! 規則 `top-family`: 親の無いウィンドウかを、`Family::Top` との比べで決めない。
//!
//! 親の無いウィンドウには、持ち主の無いもの (`Family::Top`) と持ち主のあるもの (`Family::Owned`) がある (Windows 実機
//! guest/dlgowner.golden)。`family == Family::Top` と書くと、持ち主のあるダイアログが EnumWindows・当たり判定・壊すときの
//! 他のウィンドウの数え方から黙って漏れる。親の無いウィンドウかは `family::listed` に聞き、分ける所は `match` で全ての
//! 位置を書く (足りない腕はコンパイルエラーになる)。

use crate::{Repo, Report, Rule};

/// 見る範囲。
const USER32: &str = "crates/sake/src/win/user32/";
/// 自己試験で壊すファイル。
const RETRIEVE_RS: &str = "crates/sake/src/win/user32/retrieve.rs";

/// `line` が `Family::Top` だけと比べているか (`==`・`!=`、または他の位置を挙げない `matches!`)。
fn compares_top(line: &str) -> bool {
    line.match_indices("Family::Top").any(|(at, _)| {
        let before = line[..at].trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == ':').trim_end();
        let after = line[at..].strip_prefix("Family::Top").unwrap_or_default().trim_start();
        before.ends_with("==") || before.ends_with("!=") || after.starts_with("==") || after.starts_with("!=") || (line[..at].contains("matches!(") && !line.contains("Family::Owned"))
    })
}

/// 親の無いウィンドウかを `family::listed` に聞く。
fn top_family(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under(USER32, ".rs") {
        if path.ends_with("proofs.rs") || path.ends_with("tests.rs") {
            continue;
        }
        for (number, line) in (1..).zip(text.lines()) {
            if !line.trim_start().starts_with("//") && compares_top(line) {
                report.add(path, number, "Family::Top との比べは持ち主のあるウィンドウ (Family::Owned) を漏らす (親の無いウィンドウかは family::listed に聞く)");
            }
        }
    }
}

/// 規則 top-family と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "top-family",
    kind: crate::Kind::Structure,
    about: "親の無いウィンドウかは family::listed に聞き、Family::Top との比べで決めない (持ち主のあるウィンドウが漏れる)",
    check: top_family,
    breaks: &[
        |repo| repo.edit(RETRIEVE_RS, |text| text.replacen("super::family::listed(window.family)", "window.family == super::Family::Top", 1)),
        |repo| repo.edit("crates/sake/src/win/user32/family.rs", |text| text.replacen("matches!(family, Family::Top | Family::Owned { .. })", "matches!(family, Family::Top)", 1)),
    ],
};
