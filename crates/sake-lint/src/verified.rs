//! 台帳 (docs/apis.toml) の verified は、Windows 実機の出力 (guest/<名前>.golden) に実在する行を
//! 指す。ゲストの行の名前を変えたのに台帳が古い名前のまま、という食い違いを止める。
//!
//! 一つの項目は `<名前>.golden: <行の名前>, <行の名前>, ...` か、出力の全体や終了コードを指す
//! `<名前>.golden: (<説明>)`。日本語版 Windows 実機の出力 (guest/<名前>.ja-golden) は `<名前>.ja-golden: ...`。
//! 行の名前は golden の行の `=` の前、または最初の空白の前。全ての関数に、少なくとも一つの項目がある。

use std::collections::BTreeSet;

use crate::{Repo, Report};

use crate::apis::APIS_TOML;

/// golden の行の名前。字下げした行 (`screen:` などの節の中の行) も、字下げを除いた名前を持つ。
fn names(golden: &str) -> BTreeSet<&str> {
    let mut found = BTreeSet::new();
    for line in golden.lines().map(str::trim) {
        if let Some((name, _)) = line.split_once('=') {
            found.insert(name);
        }
        if let Some(first) = line.split_whitespace().next() {
            found.insert(first);
        }
    }
    found
}

/// 台帳 `ledger` の `at` 行の一つの項目を確かめる。
pub(crate) fn item(repo: &Repo, report: &mut Report, ledger: &str, at: usize, entry: &str) {
    let found = [".ja-golden", ".golden"].into_iter().find_map(|kind| entry.split_once(&format!("{kind}: ")).map(|(guest, rest)| (format!("guest/{guest}{kind}"), rest)));
    let Some((path, rest)) = found else {
        report.add(ledger, at, format!("verified の「{entry}」が <名前>.golden: ... の形でない"));
        return;
    };
    if !repo.has(&path) {
        report.add(ledger, at, format!("verified の {path} が無い"));
        return;
    }
    if rest.starts_with('(') && rest.ends_with(')') {
        return;
    }
    let known = names(repo.text(&path));
    for name in rest.split(", ") {
        if !known.contains(name) {
            report.add(ledger, at, format!("verified の「{name}」が {path} の行に無い"));
        }
    }
}

/// verified の全ての項目が golden の行を指し、どの関数にも項目がある (verified の欄が無い関数も
/// 項目が無いものとして数える)。
pub fn verified_lines(repo: &Repo, report: &mut Report) {
    for (at, api) in crate::apis::ledger(repo, report) {
        let Some(entries) = &api.verified else {
            report.add(APIS_TOML, at, format!("{} に verified の欄が無い (確かめる Windows 実機の出力が無い)", api.name));
            continue;
        };
        if entries.is_empty() {
            report.add(APIS_TOML, at, format!("{} を確かめる Windows 実機の出力が無い", api.name));
        }
        for entry in entries {
            item(repo, report, APIS_TOML, at, entry);
        }
    }
}

/// 自己試験: ゲストの行の名前を変えたのに台帳が古い名前のまま。
pub(crate) fn renamed_line(repo: &mut Repo) {
    repo.edit("guest/gdi.golden", |text| text.replace("clip.outside.left=", "clip.left="));
}

/// 自己試験: 形の違う項目。
pub(crate) fn loose_item(repo: &mut Repo) {
    repo.edit(APIS_TOML, |text| text.replacen("verified = [\"gdi.golden: dc.ok", "verified = [\"dc.ok", 1));
}

/// 自己試験: 項目の無い関数。
pub(crate) fn empty_list(repo: &mut Repo) {
    repo.edit(APIS_TOML, |text| text.replacen("verified = [\"gdi.golden: gdiflush, direct.getpixel\"]", "verified = []", 1));
}

/// 自己試験: verified の欄そのものが無い関数。
pub(crate) fn missing_column(repo: &mut Repo) {
    repo.edit(APIS_TOML, |text| text.replacen("verified = [\"gdi.golden: gdiflush, direct.getpixel\"]\n", "", 1));
}
