//! Windows が例外を関数の中で捕まえて 0 を返す関数 (lstrcpyA・lstrcpynA・lstrlenA、
//! guest/lstr.golden) は、ゲストのアドレスに着けなくても例外を投げず、扱わない使い方で止まらず、
//! 最後のエラーも変えない。
//!
//! その実装 (crates/sake/src/win/lstr.rs) で、例外を投げる道 (`access_violation`・`Reply::Raise`)、
//! 扱わない使い方 (`unsupported(`)、最後のエラーを書く道 (`.fail(`・`set_last_error`) を使わない。

use crate::{Repo, Report, Rule};

/// 例外を捕まえる関数の実装。
const FILE: &str = "crates/sake/src/win/lstr.rs";

/// 使わない印。
const MARKS: [&str; 5] = ["access_violation", "Reply::Raise", "unsupported(", ".fail(", "set_last_error"];

/// 例外を捕まえる関数が、例外も扱わない使い方も最後のエラーも出さない。
pub fn caught_faults(repo: &Repo, report: &mut Report) {
    if !repo.has(FILE) {
        report.add(FILE, 1, "例外を捕まえる文字列の関数の実装が無い");
        return;
    }
    for (at, line) in repo.text(FILE).lines().enumerate() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        for mark in MARKS {
            if line.contains(mark) {
                report.add(FILE, at.saturating_add(1), format!("Windows は例外を関数の中で捕まえて 0 を返し、最後のエラーを変えない (guest/lstr.golden)。`{mark}` を使わない"));
            }
        }
    }
}

/// 自己試験: 書けない書き先で例外を投げる。
fn raise_on_fault(repo: &mut Repo) {
    repo.edit(FILE, |text| text.replacen("        Err(_) => Ok(Reply::Return(0)),", &format!("        Err(fault) => Ok({}(super::access_violation(0, fault))),", "Reply::Raise"), 1));
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 1] = [raise_on_fault];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "caught-faults",
    kind: crate::Kind::Pin,
    about: "例外を関数の中で捕まえる文字列の関数 (lstr*) は、例外・扱わない使い方・最後のエラーを出さない",
    check: caught_faults,
    breaks: &BREAKS,
};
