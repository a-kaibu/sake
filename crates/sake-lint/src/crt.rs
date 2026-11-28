//! ゲストの中で動く C のランタイム (guest/crt/) の台帳 (docs/crt.toml) は、guest/crt/<名前>.def の
//! export と一対一で、どの関数にも契約と、Windows 実機の出力 (guest/<名前>.golden) に実在する行がある。
//! その golden は Windows の CI のジョブ (scripts/ci/windows.sh) が実機の msvcrt.dll で出し直して比べる
//! ゲストのもの。.def の DLL は sake-crt のビルド (crates/sake-crt/build.rs) が作る。

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::doc::{self, Spanned};
use crate::{Repo, Report, Rule};

/// 台帳。
pub(crate) const CRT_TOML: &str = "docs/crt.toml";
/// export を決めるファイルの置き場。
const CRT_DIR: &str = "guest/crt/";
/// DLL を作るビルド。
const BUILD_RS: &str = "crates/sake-crt/build.rs";
/// Windows 実機でゲストを走らせる所。
const WINDOWS_SH: &str = "scripts/ci/windows.sh";

/// 台帳の一つの行。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    module: String,
    name: String,
    contract: String,
    verified: Vec<String>,
}

/// 台帳の全体。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ledger {
    function: Vec<Spanned<Row>>,
}

/// .def の DLL の名前 (LIBRARY の行の拡張子の前) と、export の名前と行。
fn exports(text: &str) -> (Option<String>, Vec<(String, usize)>) {
    let mut library = None;
    let mut out = Vec::new();
    let mut inside = false;
    for (at, line) in text.lines().enumerate() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix("LIBRARY ") {
            library = Some(name.trim().trim_end_matches(".dll").to_owned());
        } else if line == "EXPORTS" {
            inside = true;
        } else if inside && !line.is_empty() && !line.starts_with(';') {
            let name = line.split_whitespace().next().unwrap_or(line);
            out.push((name.to_owned(), at.saturating_add(1)));
        }
    }
    (library, out)
}

/// Windows の CI のジョブが走らせるゲストの名前の並び。
fn windows_guests(repo: &Repo) -> Vec<&str> {
    repo.text(WINDOWS_SH)
        .lines()
        .find_map(|line| line.trim().strip_prefix("guests=(")?.strip_suffix(')'))
        .map(|list| list.split_whitespace().collect())
        .unwrap_or_default()
}

/// 一つの行の欄と verified を確かめる。
fn row(repo: &Repo, report: &mut Report, at: usize, row: &Row, guests: &[&str]) {
    if row.contract.trim().is_empty() {
        report.add(CRT_TOML, at, format!("{} の contract が空", row.name));
    }
    if row.verified.is_empty() {
        report.add(CRT_TOML, at, format!("{} を確かめる Windows 実機の出力が無い", row.name));
    }
    for entry in &row.verified {
        crate::verified::item(repo, report, CRT_TOML, at, entry);
        if let Some((guest, _)) = entry.split_once(".golden: ")
            && !guests.contains(&guest)
        {
            report.add(CRT_TOML, at, format!("verified のゲスト {guest} を {WINDOWS_SH} が Windows 実機で走らせない"));
        }
    }
}

/// 台帳と .def の export が一対一で、どの行にも契約と実機の行がある。
pub(crate) fn crt_ledger(repo: &Repo, report: &mut Report) {
    let mut defined: BTreeMap<(String, String), (String, usize)> = BTreeMap::new();
    for (path, text) in repo.under(CRT_DIR, ".def") {
        let (library, names) = exports(text);
        let Some(library) = library else {
            report.add(path, 1, "LIBRARY の行が無い");
            continue;
        };
        if !repo.text(BUILD_RS).contains(&format!("\"{library}\"")) {
            report.add(path, 1, format!("{library} を {BUILD_RS} の RUNTIMES がビルドしない"));
        }
        for (name, at) in names {
            defined.insert((library.clone(), name), (path.to_owned(), at));
        }
    }
    if defined.is_empty() {
        report.add(CRT_DIR, 1, "export が一つも読めない");
    }
    let guests = windows_guests(repo);
    let mut listed: BTreeMap<(String, String), usize> = BTreeMap::new();
    if let Some(ledger) = doc::load::<Ledger>(repo, CRT_TOML, report) {
        for spanned in &ledger.value.function {
            let at = ledger.line(spanned);
            let function = spanned.get_ref();
            let key = (function.module.clone(), function.name.clone());
            if let Some(first) = listed.insert(key.clone(), at) {
                report.add(CRT_TOML, at, format!("{}!{} が {first} 行目と二度並ぶ", key.0, key.1));
            }
            if !defined.contains_key(&key) {
                report.add(CRT_TOML, at, format!("{}!{} が {CRT_DIR}{}.def の export に無い", key.0, key.1, key.0));
            }
            row(repo, report, at, function, &guests);
        }
    }
    for ((module, name), (path, at)) in defined {
        if !listed.contains_key(&(module.clone(), name.clone())) {
            report.add(&path, at, format!("{module}!{name} が台帳 {CRT_TOML} に無い (契約と Windows 実機の行を書く)"));
        }
    }
}

/// export を足して台帳に書かない。
pub(crate) fn new_export(repo: &mut Repo) {
    repo.append("guest/crt/msvcrt.def", "atexit\n");
}

/// 台帳から関数を消す (export は残る)。
pub(crate) fn dropped_row(repo: &mut Repo) {
    repo.edit(CRT_TOML, |text| text.replacen(&["name = \"str", "len\""].concat(), "name = \"strlen_gone\"", 1));
}

/// 実機の出力の行の名前を変えたのに台帳が古い名前のまま。
pub(crate) fn stale_line(repo: &mut Repo) {
    repo.edit("guest/crt.golden", |text| text.replace("strstr.empty=", "strstr.blank="));
}

/// Windows の CI のジョブから crt を外す。
pub(crate) fn not_on_windows(repo: &mut Repo) {
    repo.edit(WINDOWS_SH, |text| text.replacen(" x87 crt)", " x87)", 1));
}

/// DLL をビルドの並びから外す。
pub(crate) fn not_built(repo: &mut Repo) {
    repo.edit(BUILD_RS, |text| text.replacen("[\"msvcrt\"]", "[]", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "crt-ledger",
    about: "ゲストの C のランタイムの export (guest/crt/*.def) は、どれも台帳 docs/crt.toml に契約と Windows 実機で出し直す golden の行と一緒に並ぶ",
    check: crt_ledger,
    breaks: &[new_export, dropped_row, stale_line, not_on_windows, not_built],
};
