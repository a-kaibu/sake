//! ゲストの一覧 (guest/guests.toml): 試験のゲストを足すときに書く唯一の所。
//!
//! sake-testkit の build.rs がここからゲストをビルドして定数を作り、CI の Windows のジョブは
//! `sake-guest --list` でここの順に実機で動かす。ゲストの源を一覧に載せ忘れると、ビルドも実機との比較も
//! されずに黙って残る。手で書いた実行ファイルの定数は一覧と二重になる。

use serde::Deserialize;


use crate::doc::{self, Spanned};
use crate::{Repo, Report, Rule};

/// ゲストの一覧。
pub(crate) const GUESTS_TOML: &str = "guest/guests.toml";
/// 試験のゲストの定数。
const TESTKIT_RS: &str = "crates/sake-testkit/src/lib.rs";

/// 一覧の一つのゲスト (sake-lint が見る欄。欄の全体は sake-testkit の build.rs が確かめる)。
#[derive(Debug, Deserialize)]
pub(crate) struct Guest {
    /// guest/<name>.c。
    pub(crate) name: String,
    /// guest/<name>.golden があり、CI の Windows 実機と比べる。
    #[serde(default)]
    pub(crate) golden: bool,
    /// sake (実ホスト) を動かす ANSI コードページ。
    pub(crate) codepage: Option<u16>,
    /// false なら /SAFESEH:NO で link する。
    #[serde(default = "safeseh_default")]
    pub(crate) safeseh: bool,
}

/// 既定は lld-link の既定の /SAFESEH。
const fn safeseh_default() -> bool {
    true
}

/// 一覧の全体。
#[derive(Debug, Deserialize)]
struct List {
    guest: Vec<Spanned<Guest>>,
}

/// 一覧を読む (一覧の順。読めなければ報告して空)。行は各ゲストの見出しの行。
pub(crate) fn listed(repo: &Repo, report: &mut Report) -> Vec<(usize, Guest)> {
    let Some(list) = doc::load::<List>(repo, GUESTS_TOML, report) else { return Vec::new() };
    let lines: Vec<usize> = list.value.guest.iter().map(|entry| list.line(entry)).collect();
    lines.into_iter().zip(list.value.guest.into_iter().map(Spanned::into_inner)).collect()
}

/// guest/ の C の源 (DLL のゲストは guest/<名前>.def を持つ) はどれも一覧にあり、一覧のゲストはどれも源を持ち、
/// sake-testkit は実行ファイルの定数を手で書かない。
pub(crate) fn guests_listed(repo: &Repo, report: &mut Report) {
    let guests = listed(repo, report);
    if guests.is_empty() {
        report.add(GUESTS_TOML, 1, "ゲストが一つも無い");
    }
    let mut seen: Vec<&str> = Vec::new();
    for (at, guest) in &guests {
        if seen.contains(&guest.name.as_str()) {
            report.add(GUESTS_TOML, *at, format!("{} が二度ある", guest.name));
        }
        seen.push(&guest.name);
        if !repo.has(&format!("guest/{}.c", guest.name)) {
            report.add(GUESTS_TOML, *at, format!("guest/{}.c が無い", guest.name));
        }
    }
    for (path, _) in repo.under("guest/", ".c") {
        let Some(name) = path.strip_prefix("guest/").and_then(|name| name.strip_suffix(".c")) else { continue };
        if name.contains('/') || repo.has(&format!("guest/{name}.def")) {
            continue;
        }
        if !seen.contains(&name) {
            report.add(path, 1, format!("{GUESTS_TOML} に無く、ビルドも Windows 実機との比較もされない"));
        }
    }
    for (at, line) in repo.text(TESTKIT_RS).lines().enumerate() {
        if line.contains(".exe\"))") {
            report.add(TESTKIT_RS, at.saturating_add(1), format!("ゲストの実行ファイルの定数を手で書いている ({GUESTS_TOML} から build.rs が作る)"));
        }
    }
}

/// 規則 guests-listed と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "guests-listed",
    kind: crate::Kind::Ledger,
    about: "guest/ のゲストの源はどれも guest/guests.toml にあり (ビルドと Windows 実機の比較の唯一の出所)、sake-testkit は実行ファイルの定数を手で書かない",
    check: guests_listed,
    breaks: &[
        |repo| repo.append("guest/unlisted.c", "void entry(void) {}"),
        |repo| repo.append(GUESTS_TOML, "[[guest]]\nname = \"missing\"\nabout = \"x\""),
        |repo| repo.append(GUESTS_TOML, "[[guest]]\nname = \"tls\"\nabout = \"x\""),
        |repo| repo.append(TESTKIT_RS, "pub const OTHER: &[u8] = include_bytes!(concat!(env!(\"OUT_DIR\"), \"/other.exe\"));"),
    ],
};
