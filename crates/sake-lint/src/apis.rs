//! 互換層の関数の台帳: 実装の表 (`api!`) と docs/apis.toml の関数、扱わない使い方の列挙子 (`<DLL>Case::<名前>`) が一致する。引数の数は処理の関数の
//! 引数の型から決まる (`api::arity`) ので台帳に書かない。

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::doc::{self, Spanned};
use crate::{Repo, Report, Rule};

/// 台帳。
pub(crate) const APIS_TOML: &str = "docs/apis.toml";
/// 関数の表のある所。
const WIN_DIR: &str = "crates/sake/src/win/";
/// kernel32 の扱わない使い方の列挙。
const KERNEL32_CASES: &str = "crates/sake/src/win/kernel32/cases.rs";
/// 表が読めないときに指す所。
pub(crate) const API_RS: &str = "crates/sake/src/win/api.rs";

/// 台帳の一つの関数。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Api {
    pub(crate) module: String,
    pub(crate) name: String,
    pub(crate) contract: String,
    pub(crate) unsupported: Vec<String>,
    /// 確かめる Windows 実機の出力。欄の無いことは lint verified-lines が名指しで拒む。
    #[serde(default)]
    pub(crate) verified: Option<Vec<String>>,
}

/// 台帳の全体。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ledger {
    api: Vec<Spanned<Api>>,
}

/// 台帳の関数と、その見出しの行。読めなければ報告して空。
pub(crate) fn ledger(repo: &Repo, report: &mut Report) -> Vec<(usize, Api)> {
    let Some(ledger) = doc::load::<Ledger>(repo, APIS_TOML, report) else { return Vec::new() };
    ledger.value.api.iter().map(|api| (ledger.line(api), api.get_ref().clone())).collect()
}

/// 関数の表の行 `api!(Kernel32, "Name", handler…)` が始まる所ごとに、DLL の名前 (小文字) と関数の名前。
/// マクロの定義の `$dll` の行は名前を持たないので返さない。
pub(crate) fn api_rows(code: &str) -> Vec<(String, &str)> {
    code.match_indices("api!(")
        .filter_map(|(at, found)| {
            let rest = code.get(at.saturating_add(found.len())..)?;
            let (dll, rest) = rest.split_once(',')?;
            let dll = dll.trim();
            if dll.is_empty() || !dll.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') || !dll.starts_with(|c: char| c.is_ascii_uppercase()) {
                return None;
            }
            let name = rest.trim_start().strip_prefix('"')?.split_once('"')?.0;
            Some((dll.to_ascii_lowercase(), name))
        })
        .collect()
}

/// 互換層の関数の表と台帳 (docs/apis.toml) が一致し、扱わない使い方が両方にある。
pub(crate) fn api_ledger(repo: &Repo, report: &mut Report) {
    let mut table = BTreeSet::new();
    let sources: Vec<(&str, &str)> = repo.under(WIN_DIR, ".rs").collect();
    // 関数の表の `api!(...)` と、COM の仮想関数の表の実装した方法の行 (`Slot::Api(api!(...))`)。表を一行で書いても (`= [api!(..)];`) 読む。
    let rows = sources.iter().flat_map(|(_, text)| text.lines()).map(crate::code);
    for line in rows {
        for (module, name) in api_rows(line) {
            // 継承した COM のメソッドは複数の仮想関数表に載る。通常の import は一意。
            if !table.insert((module.clone(), name.to_owned())) && !line.trim_start().starts_with("Slot::Api(") {
                report.add(API_RS, 1, format!("{module}!{name} が実装の表に重複している"));
            }
        }
    }
    if table.is_empty() {
        report.add(API_RS, 1, "関数の表を読めない");
    }
    let entries = ledger(repo, report);
    for (at, api) in entries.iter().filter(|(_, api)| api.contract.trim().is_empty()) {
        report.add(APIS_TOML, *at, format!("{}!{} の contract が空", api.module, api.name));
    }
    let ledger: BTreeSet<(String, String)> = entries.iter().map(|(_, api)| (api.module.clone(), api.name.clone())).collect();
    if ledger.len() != entries.len() {
        report.add(APIS_TOML, 1, "同じ API を重複して登録している");
    }
    for missing in table.difference(&ledger) {
        report.add(APIS_TOML, 1, format!("{}!{} が台帳に無い", missing.0, missing.1));
    }
    for extra in ledger.difference(&table) {
        report.add(APIS_TOML, 1, format!("{}!{} は実装の表に無い", extra.0, extra.1));
    }
    // 16 ビットの関数の使い方は、その台帳 (docs/win16-apis.toml) に載る。
    let win16 = crate::win16::entries(repo, report);
    let cases: Vec<Listed<'_>> = entries
        .iter()
        .map(|(at, api)| Listed { file: APIS_TOML, at: *at, name: &api.name, cases: &api.unsupported })
        .chain(win16.iter().map(|(at, api)| Listed { file: crate::win16::WIN16_TOML, at: *at, name: &api.name, cases: &api.unsupported }))
        .collect();
    cases_listed(&sources, &cases, report);
    foreign_cases(&sources, &entries, report);
}

/// 列挙 (`cases!`) の宣言のファイルか。
fn declares_cases(path: &str) -> bool {
    path.ends_with("/cases.rs")
}

/// `<DLL>Case::<列挙子>` の形の名前を、行の中から順に返す。
fn case_paths(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = line;
    while let Some(at) = rest.find("Case::") {
        let head = &rest[..at];
        let start = head.rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map_or(0, |i| i.saturating_add(1));
        let ty = &head[start..];
        let tail = &rest[at.saturating_add("Case::".len())..];
        let end = tail.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(tail.len());
        let variant = &tail[..end];
        if ty.starts_with(|c: char| c.is_ascii_uppercase()) && variant.starts_with(|c: char| c.is_ascii_uppercase()) {
            found.push(format!("{ty}Case::{variant}"));
        }
        rest = &tail[end..];
    }
    found
}

/// 台帳の一つの関数の、扱わない使い方。
struct Listed<'a> {
    file: &'static str,
    at: usize,
    name: &'a str,
    cases: &'a [String],
}

/// 扱わない使い方の列挙子の、宣言・実装での使用・台帳 (docs/apis.toml と docs/win16-apis.toml) の三つが一致する。
fn cases_listed(sources: &[(&str, &str)], entries: &[Listed<'_>], report: &mut Report) {
    // 宣言: `cases! { …  XCase, X {` の後の `名前 = "説明",` の行。
    let mut declared = Vec::new();
    for (path, text) in sources.iter().filter(|(path, _)| declares_cases(path)) {
        let mut current: Option<&str> = None;
        for (at, line) in text.lines().enumerate() {
            let line = line.trim();
            if let Some((ty, _)) = line.split_once("Case, ").filter(|(_, rest)| rest.ends_with('{')) {
                current = Some(ty);
            } else if line == "}" {
                current = None;
            } else if let (Some(ty), Some((variant, _))) = (current, line.split_once(" = \"")) {
                declared.push((format!("{ty}Case::{variant}"), *path, at.saturating_add(1)));
            }
        }
    }
    if declared.is_empty() {
        report.add(API_RS, 1, "扱わない使い方の列挙 (cases.rs) を読めない");
    }
    let names: BTreeSet<&str> = declared.iter().map(|(name, _, _)| name.as_str()).collect();
    let listed: BTreeSet<&str> = entries.iter().flat_map(|entry| entry.cases.iter().map(String::as_str)).collect();
    // 使用: 宣言のファイルの外の `XCase::名前`。
    let mut used = BTreeSet::new();
    for (path, text) in sources.iter().filter(|(path, _)| !declares_cases(path)) {
        for (at, line) in text.lines().enumerate().filter(|(_, line)| !line.trim_start().starts_with("//")) {
            for case in case_paths(line) {
                if !listed.contains(case.as_str()) {
                    report.add(path, at.saturating_add(1), format!("扱わない使い方 {case} が台帳 ({APIS_TOML}・{}) に無い", crate::win16::WIN16_TOML));
                }
                used.insert(case);
            }
        }
    }
    for (name, path, at) in declared.iter().filter(|(name, _, _)| !used.contains(name)) {
        report.add(path, *at, format!("扱わない使い方 {name} を実装が使わない (列挙から消す)"));
    }
    // 台帳の扱わない使い方は、列挙にある列挙子である (古い項目を残さない)。
    for entry in entries {
        for case in entry.cases.iter().filter(|case| !names.contains(case.as_str())) {
            report.add(entry.file, entry.at, format!("{}: 台帳の扱わない使い方 {case} は列挙に無い", entry.name));
        }
    }
}

/// 台帳の扱わない使い方は、その関数の DLL のものか、その DLL の実装が呼ぶ DLL のものである (他の関数の項目を写し間違えない)。
/// 実装のフォルダーの無い DLL (sake 自身の関数) は調べない。
fn foreign_cases(sources: &[(&str, &str)], entries: &[(usize, Api)], report: &mut Report) {
    let mut called: BTreeMap<(&str, String), bool> = BTreeMap::new();
    for (at, api) in entries {
        for case in &api.unsupported {
            let Some((owner, _)) = case.split_once("Case::") else { continue };
            let known = *called.entry((api.module.as_str(), owner.to_owned())).or_insert_with(|| calls(sources, &api.module, owner));
            if !known {
                report.add(APIS_TOML, *at, format!("{}!{}: 扱わない使い方 {case} は、{} の実装が呼ばない DLL のもの", api.module, api.name, api.module));
            }
        }
    }
}

/// DLL `module` の実装が、列挙 `<owner>Case` を持つ DLL (か共通の核) そのものか、その名前を使うか、その扱わない使い方を呼び手の関数の
/// 名前で返す共通の関数 ([`reporting`]) を使うか。実装が無ければ真。
fn calls(sources: &[(&str, &str)], module: &str, owner: &str) -> bool {
    let lower = owner.to_ascii_lowercase();
    let home = declaring(sources, owner).unwrap_or(&lower);
    let folder = format!("{WIN_DIR}{module}/");
    let shared = reporting(sources, &format!("{lower}case"));
    let mut files = sources.iter().filter(|(path, _)| path.starts_with(&folder)).peekable();
    if home == module || files.peek().is_none() {
        return true;
    }
    let named: BTreeSet<&str> = files.clone().flat_map(|(_, text)| words(text)).collect();
    if named.contains(lower.as_str()) || named.contains(home) || named.iter().any(|word| shared.contains(word)) {
        return true;
    }
    // 自分の関数を持たず、他の DLL の処理を表に並べるだけの DLL (xaudio2_8) は、その DLL と同じ。
    !named.contains("fn") && files.flat_map(|(_, text)| text.lines()).filter_map(|line| line.strip_prefix("use crate::win::")?.split_once("::")).any(|(next, _)| next != "api" && calls(sources, next, owner))
}

/// 列挙 `<owner>Case` を宣言する cases.rs のフォルダーの名前 (DLL の名前。x3daudio1_7 の列挙は `X3daudioCase`)。
fn declaring<'a>(sources: &[(&'a str, &'a str)], owner: &str) -> Option<&'a str> {
    let head = format!("{owner}Case, ");
    let (path, _) = sources.iter().find(|(path, text)| declares_cases(path) && text.lines().any(|line| line.trim().starts_with(&head)))?;
    Some(path.strip_prefix(WIN_DIR)?.split_once('/')?.0)
}

/// 列挙 `cases` (小文字) を使う共通の部品 (win/ の直下のファイル) の、呼び手の関数の名前 `api` を受け取る関数の名前。
fn reporting<'a>(sources: &[(&'a str, &'a str)], cases: &str) -> BTreeSet<&'a str> {
    let common = sources.iter().filter(|(path, text)| path.strip_prefix(WIN_DIR).is_some_and(|name| !name.contains('/')) && words(text).any(|word| word.eq_ignore_ascii_case(cases)));
    common
        .flat_map(|(_, text)| text.lines().map(crate::code))
        .filter(|line| line.contains("api: &'static str"))
        .filter_map(|line| line.split_once("fn ")?.1.split(['(', '<']).next())
        .collect()
}

/// 注釈を除いた `text` の名前の並び。
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.lines().map(crate::code).flat_map(|line| line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')))
}

/// 規則 api-ledger と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "api-ledger",
    kind: crate::Kind::Ledger,
    about: "実装している関数の表と docs/apis.toml が一致し、扱わない使い方の列挙子は宣言・使用・台帳が一致する",
    check: api_ledger,
    breaks: &[
        |repo| repo.append(API_RS, "\napi!(User32, \"PtInRect\", pt_in_rect),\n"),
        |repo| repo.append(API_RS, "\npub static ONE: [Api; 1] = [api!(User32, \"UnlistedCall\", unlisted_call)];\n"),
        |repo| repo.edit(APIS_TOML, |text| {
            let last = text.rsplit_once("[[api]]").map_or("", |(_, entry)| entry);
            format!("{text}\n[[api]]{last}")
        }),
        |repo| repo.edit(APIS_TOML, |text| text.replacen("name = \"SetEvent\"", "name = \"ResetEvent\"", 1)),
        |repo| repo.edit("crates/sake/src/win/kernel32/file.rs", |text| text.replacen("Kernel32Case::ReadConsoleOutput", "Kernel32Case::UnknownOverlapped", 1)),
        |repo| repo.edit(KERNEL32_CASES, |text| text.replacen("Kernel32Case, Kernel32 {\n", "Kernel32Case, Kernel32 {\n        Unused = \"使われない使い方\",\n", 1)),
        // 使う列挙子を台帳のどの関数からも消す (同じ列挙子を使う関数が複数あっても、並びの書き方が違っても見つける)。
        |repo| repo.edit(APIS_TOML, |text| text.replace("User32Case::SystemMessageToOtherProcess", "User32Case::Broadcast")),
        |repo| repo.edit(APIS_TOML, |text| text.replacen("unsupported = [", "unsupported = [\"Kernel32Case::NoLongerStopped\", ", 1)),
        |repo| repo.edit(APIS_TOML, |text| text.replacen("contract = \"", "contract = \" \"\n# ", 1)),
        // 他の DLL の関数の扱わない使い方を、呼ばない DLL の関数へ写し間違える。
        |repo| repo.edit(APIS_TOML, |text| text.replacen("unsupported = [\"Kernel32Case::DriveNameUnmeasured\"", "unsupported = [\"Wtsapi32Case::OtherThreadsWindow\"", 1)),
        // 16 ビットの関数の使い方を、その台帳から消す。
        |repo| repo.edit(crate::win16::WIN16_TOML, |text| text.replace(", \"Win16Case::ObjectKind\"", "")),
        // 名前に `_` のある DLL (ws2_32) の表の行も読む。
        |repo| repo.edit(APIS_TOML, |text| text.replacen("name = \"WSAStartup\"", "name = \"WSAStartupEx\"", 1)),
    ],
};

/// 関数の表のファイル `text` にある、DLL `dll` の関数の名前 (`api!(<dll>, "名前"` の名前) と行。
pub(crate) fn table_names<'a>(text: &'a str, dll: &str) -> Vec<(usize, &'a str)> {
    let head = format!("api!({dll}, \"");
    let mut names = Vec::new();
    for (at, line) in text.lines().enumerate() {
        if let Some(rest) = line.trim_start().strip_prefix(&head)
            && let Some((name, _)) = rest.split_once('"')
        {
            names.push((at.saturating_add(1), name));
        }
    }
    names
}
