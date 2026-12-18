//! レジストリの関数は最後のエラーを変えない (guest/registry.golden: 各行の前に 1234 にした最後の
//! エラーが、成功でも失敗でもそのまま残る)。関数の値がエラーの番号そのもの。
//!
//! レジストリの実装 (crates/sake/src/win/advapi32/registry.rs) で、最後のエラーを書く道 (`.fail(`・
//! `set_last_error`) と、最後のエラーの型 (`WinError`) を使わない。

use crate::{Repo, Report, Rule};

/// レジストリの実装。
const FILE: &str = "crates/sake/src/win/advapi32/registry.rs";

/// 最後のエラーを書く印。
const MARKS: [&str; 3] = [".fail(", "set_last_error", "WinError"];

/// レジストリの関数が最後のエラーを書かない。
pub fn registry_codes(repo: &Repo, report: &mut Report) {
    if !repo.has(FILE) {
        report.add(FILE, 1, "レジストリの実装が無い");
        return;
    }
    for (at, line) in repo.text(FILE).lines().enumerate() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        for mark in MARKS {
            if line.contains(mark) {
                report.add(FILE, at.saturating_add(1), format!("レジストリの関数は最後のエラーを変えない (Windows 実機で測った)。`{mark}` を使わず、エラーの番号を関数の値で返す"));
            }
        }
    }
}

/// 自己試験: 無いキーで最後のエラーを書く。
fn fail_on_missing(repo: &mut Repo) {
    repo.edit(FILE, |text| format!("{text}\nfn broken(win: &mut Windows, env: &mut Env<'_>, at: At) -> Result<Reply, End> {{ win{}env, at.thread, super::error::WinError(2), 2) }}\n", ".fail("));
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 1] = [fail_on_missing];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "registry-codes",
    kind: crate::Kind::Pin,
    about: "レジストリの関数は最後のエラーを変えず、エラーの番号を関数の値で返す (registry.rs で .fail・set_last_error・WinError を使わない)",
    check: registry_codes,
    breaks: &BREAKS,
};
