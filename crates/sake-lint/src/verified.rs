//! 台帳 (docs/apis.toml) の verified は、Windows 実機の出力 (guest/<名前>.golden) に実在する行を
//! 指す。ゲストの行の名前を変えたのに台帳が古い名前のまま、という食い違いを止める。
//!
//! 一つの項目は `<名前>.golden: <行の名前>, <行の名前>, ...` か、出力の全体や終了コードを指す
//! `<名前>.golden: (<説明>)`。行の名前は golden の行の `=` の前、または最初の空白の前。全ての
//! 関数に、少なくとも一つの項目がある。

use std::collections::BTreeSet;

use crate::{Repo, Report};

const APIS_TOML: &str = "docs/apis.toml";

/// golden の行の名前。
fn names(golden: &str) -> BTreeSet<&str> {
    let mut found = BTreeSet::new();
    for line in golden.lines().map(str::trim_end) {
        if let Some((name, _)) = line.split_once('=') {
            found.insert(name);
        }
        if let Some(first) = line.split_whitespace().next() {
            found.insert(first);
        }
    }
    found
}

/// `"..."` の中身の列。
fn quoted(value: &str) -> Vec<&str> {
    value.split('"').skip(1).step_by(2).collect()
}

/// 一つの項目を確かめる。
fn item(repo: &Repo, report: &mut Report, at: usize, entry: &str) {
    let Some((guest, rest)) = entry.split_once(".golden: ") else {
        report.add(APIS_TOML, at, format!("verified の「{entry}」が <名前>.golden: ... の形でない"));
        return;
    };
    let path = format!("guest/{guest}.golden");
    if !repo.has(&path) {
        report.add(APIS_TOML, at, format!("verified の {path} が無い"));
        return;
    }
    if rest.starts_with('(') && rest.ends_with(')') {
        return;
    }
    let known = names(repo.text(&path));
    for name in rest.split(", ") {
        if !known.contains(name) {
            report.add(APIS_TOML, at, format!("verified の「{name}」が {path} の行に無い"));
        }
    }
}

/// verified の全ての項目が golden の行を指し、どの関数にも項目がある (verified の欄が無い関数も
/// 項目が無いものとして数える)。
pub fn verified_lines(repo: &Repo, report: &mut Report) {
    let mut name = String::new();
    // いまの [[api]] の始まりの行と、そこに verified の欄があったか。
    let mut open: Option<(usize, bool)> = None;
    let close = |open: Option<(usize, bool)>, name: &str, report: &mut Report| {
        if let Some((start, false)) = open {
            report.add(APIS_TOML, start, format!("{name} に verified の欄が無い (確かめる Windows 実機の出力が無い)"));
        }
    };
    for (index, line) in repo.text(APIS_TOML).lines().enumerate() {
        let at = index.saturating_add(1);
        let line = line.trim();
        if line.starts_with("[[") {
            close(open.take(), &name, report);
            if line == "[[api]]" {
                open = Some((at, false));
            }
        } else if line.starts_with("verified") && let Some((start, _)) = open {
            open = Some((start, true));
        }
        if let Some(value) = line.strip_prefix("name = ") {
            value.trim_matches('"').clone_into(&mut name);
        } else if let Some(value) = line.strip_prefix("verified = ") {
            let entries = quoted(value);
            if entries.is_empty() {
                report.add(APIS_TOML, at, format!("{name} を確かめる Windows 実機の出力が無い"));
            }
            for entry in entries {
                item(repo, report, at, entry);
            }
        }
    }
    close(open, &name, report);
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
