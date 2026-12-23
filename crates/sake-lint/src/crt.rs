//! ゲストの中で動く C のランタイム (guest/crt/) の台帳 (docs/crt.toml) は、guest/crt/<名前>.def の
//! export と一対一で、どの関数にも契約と、Windows 実機の出力 (guest/<名前>.golden) に実在する行がある。
//! その golden を Windows 実機で出し直して比べることは lint golden-on-windows が確かめる。.def の DLL は sake-crt のビルド (crates/sake-crt/build.rs) が作る。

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
/// C のランタイムの扱わない使い方を止める所。
const CASES_RS: &str = "crates/sake/src/win/crt/mod.rs";
/// C のランタイムの扱わない使い方の列挙。
const CRT_CASES_RS: &str = "crates/sake/src/win/crt/cases.rs";
/// C の側の止める呼び出し。
const STOP_CALL: &str = "CrtUnsupported(\"";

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

/// 一つの行の欄と verified を確かめる。
fn row(repo: &Repo, report: &mut Report, at: usize, row: &Row) {
    if row.contract.trim().is_empty() {
        report.add(CRT_TOML, at, format!("{} の contract が空", row.name));
    }
    if row.verified.is_empty() {
        report.add(CRT_TOML, at, format!("{} を確かめる Windows 実機の出力が無い", row.name));
    }
    for entry in &row.verified {
        crate::verified::item(repo, report, CRT_TOML, at, entry);
    }
}

/// C のランタイムが `CrtUnsupported("関数", "使い方")` で渡す組は、どれも互換層の CASES にある
/// (無ければ、止めたつもりの所が「知らない使い方」で壊れる)。
fn stop_cases(repo: &Repo, report: &mut Report) {
    let known = repo.text(CASES_RS).replace("\r\n", "\n");
    // 列挙子の説明の文から名前へ (`名前 = "説明",` の行)。
    let names: Vec<(&str, &str)> = repo.text(CRT_CASES_RS).lines().filter_map(|line| line.trim().split_once(" = \"")).map(|(name, text)| (text.trim_end_matches("\",").trim_end_matches('"'), name)).collect();
    let mut used: Vec<String> = Vec::new();
    for (path, text) in repo.under(CRT_DIR, ".c").chain(repo.under(CRT_DIR, ".h")) {
        for (at, line) in text.lines().enumerate() {
            let Some(rest) = line.split_once(STOP_CALL).map(|(_, rest)| rest) else { continue };
            let quoted: Vec<&str> = rest.split('"').step_by(2).take(2).collect();
            let pair = match quoted.as_slice() {
                [api, case] => names.iter().find(|(text, _)| text == case).map_or_else(String::new, |(_, name)| format!("        api: \"{api}\",\n        case: CrtCase::{name},\n")),
                _ => String::new(),
            };
            if pair.is_empty() || !known.contains(&pair) {
                report.add(path, at.saturating_add(1), format!("止める組が {CASES_RS} の CASES に無い (api の文字と CrtCase の列挙子の組で書く)"));
            }
            used.push(pair);
        }
    }
    // CASES の組は `Case {` の後の二行。
    for (at, line) in known.lines().enumerate() {
        let Some(case) = known.lines().nth(at.saturating_add(1)).filter(|next| line.starts_with("        api: \"") && next.starts_with("        case: CrtCase::")) else { continue };
        if !used.contains(&format!("{line}\n{case}\n")) {
            report.add(CASES_RS, at.saturating_add(1), "C のランタイムがこの組で止めない (使わない組を消す)");
        }
    }
}

/// 台帳の関数の名前。
pub(crate) fn names(repo: &Repo, report: &mut Report) -> Vec<String> {
    let Some(ledger) = doc::load::<Ledger>(repo, CRT_TOML, report) else { return Vec::new() };
    ledger.value.function.iter().map(|function| function.get_ref().name.clone()).collect()
}

/// 台帳と .def の export が一対一で、どの行にも契約と実機の行がある。
pub(crate) fn crt_ledger(repo: &Repo, report: &mut Report) {
    stop_cases(repo, report);
    let mut defined: BTreeMap<(String, String), (String, usize)> = BTreeMap::new();
    for (path, text) in repo.under(CRT_DIR, ".def") {
        let (library, names) = exports(text);
        let Some(library) = library else {
            report.add(path, 1, "LIBRARY の行が無い");
            continue;
        };
        // 組の一つ目 (DLL の名前) だけを見る。C のファイルの並びにも同じ名前がある。
        if !repo.text(BUILD_RS).contains(&format!("(\"{library}\", ")) {
            report.add(path, 1, format!("{library} を {BUILD_RS} の RUNTIMES がビルドしない"));
        }
        for (name, at) in names {
            defined.insert((library.clone(), name), (path.to_owned(), at));
        }
    }
    if defined.is_empty() {
        report.add(CRT_DIR, 1, "export が一つも読めない");
    }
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
            row(repo, report, at, function);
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
    repo.append("guest/crt/msvcrt.def", "_cwait\n");
}

/// 台帳から関数を消す (export は残る)。
pub(crate) fn dropped_row(repo: &mut Repo) {
    repo.edit(CRT_TOML, |text| text.replacen(&["name = \"str", "len\""].concat(), "name = \"strlen_gone\"", 1));
}

/// 実機の出力の行の名前を変えたのに台帳が古い名前のまま。
pub(crate) fn stale_line(repo: &mut Repo) {
    repo.edit("guest/crt.golden", |text| text.replace("strstr.empty=", "strstr.blank="));
}

/// C の側の止める組の文字を、互換層の組と食い違わせる。
pub(crate) fn unknown_stop(repo: &mut Repo) {
    repo.edit("guest/crt/msvcrt/startup.c", |text| text.replacen("を含む引数の展開 (dowildcard)\")", "の展開\")", 1));
}

/// 二つの単位の型で取り込むひな型 (.h) が、互換層の組に無い組で止める。
pub(crate) fn unknown_stop_in_template(repo: &mut Repo) {
    repo.append("guest/crt/msvcrt/text.h", "static void gone(void) {\n    CrtUnsupported(\"wcstok\", \"どこにも無い使い方\");\n}\n");
}

/// 扱えるようにして呼ばなくなった組が、互換層に残る。
pub(crate) fn unused_stop(repo: &mut Repo) {
    repo.edit("guest/crt/msvcrt/startup.c", |text| text.replacen("CrtUnsupported(", "(void)(", 1));
}

/// DLL をビルドの並びから外す。
pub(crate) fn not_built(repo: &mut Repo) {
    repo.edit(BUILD_RS, |text| text.replacen("(\"msvcrt\", \"/base:0x77000000\"", "(\"msvcrt_gone\", \"/base:0x77000000\"", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "crt-ledger",
    kind: crate::Kind::Ledger,
    about: "ゲストの C のランタイムの export (guest/crt/*.def) は、どれも台帳 docs/crt.toml に契約と Windows 実機の golden の行と一緒に並び、sake-crt がその DLL をビルドする",
    check: crt_ledger,
    breaks: &[new_export, dropped_row, stale_line, not_built, unknown_stop, unknown_stop_in_template, unused_stop],
};

/// C のランタイムの C のソースは `long double` を書かない。i686-pc-windows-msvc の clang では `long double` が
/// double と同じ 64 ビットで、80 ビットの途中の値を持たせたつもりでも引数や戻り値で黙って double へ丸まる
/// (ldexp と pow の非正規化数の切り捨てが効かなかった)。80 ビットの値は math.c の `extended_bits` に置く。
fn crt_extended(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under(CRT_DIR, ".c").chain(repo.under(CRT_DIR, ".h")) {
        for (at, line) in text.lines().enumerate() {
            if line.contains("long double") {
                report.add(path, at.saturating_add(1), "long double はこの対象で 64 ビット (80 ビットの値は extended_bits に置く)");
            }
        }
    }
}

/// 80 ビットのつもりで long double を書く。
pub(crate) fn long_double(repo: &mut Repo) {
    repo.edit("guest/crt/msvcrt/math.c", |text| text.replacen("    extended_bits wide;\n", "    long double wide;\n", 1));
}

/// 規則。
pub(crate) const EXTENDED_RULE: Rule = Rule {
    id: "crt-extended",
    kind: crate::Kind::Structure,
    about: "ゲストの C のランタイムは long double (この対象では 64 ビット) を書かず、x87 の 80 ビットの値は extended_bits に置く",
    check: crt_extended,
    breaks: &[long_double],
};
