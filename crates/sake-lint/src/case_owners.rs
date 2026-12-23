//! 規則 `case-owners`: 扱わない使い方で止める所が名指す関数の、docs/apis.toml の unsupported に、その使い方がある。
//!
//! 規則 `api-ledger` は、使い方がどれかの関数の項目にあることだけを見る。同じ使い方を複数の関数が使うと、一つの関数の項目が空に
//! なっても、他の関数の項目で通ってしまう (DefWindowProcA の unsupported が `[]` になったまま通った)。ここは、文字列か、その関数の中の
//! `const API` で名指した関数の項目を見る。引数で受けた名前は、ソースの行からは
//! 関数が決まらないので見ない。

use std::collections::BTreeMap;

use crate::apis::{APIS_TOML, ledger};
use crate::{Repo, Report, Rule};

/// 見る範囲。
const WIN_DIR: &str = "crates/sake/src/win/";
/// 自己試験で壊すファイル。
const TITLE_ICONS_RS: &str = "crates/sake/src/win/user32/title_icons.rs";

/// `line` が `const API: &str = "名前"` なら、その名前。
fn declared(line: &str) -> Option<&str> {
    let (_, rest) = line.split_once("const API: &")?;
    let rest = rest.strip_prefix("'static ").unwrap_or(rest);
    rest.strip_prefix("str = \"")?.split_once('"').map(|(name, _)| name)
}

/// `line` の `unsupported(名前, XCase::使い方` ごとに、文字列で名指した関数 (`API` なら `None`) と使い方。
fn raised(line: &str) -> Vec<(Option<&str>, String)> {
    line.match_indices("unsupported(")
        .filter_map(|(at, found)| {
            let (name, rest) = line.get(at.saturating_add(found.len())..)?.split_once(", ")?;
            let name = match name.strip_prefix('"').and_then(|name| name.strip_suffix('"')) {
                Some(name) => Some(name),
                None if name == "API" => None,
                None => return None,
            };
            let end = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != ':').unwrap_or(rest.len());
            let mut parts = rest.get(..end)?.rsplit("::");
            let (variant, cases) = (parts.next()?, parts.next()?);
            (cases.ends_with("Case") && variant.starts_with(|c: char| c.is_ascii_uppercase())).then(|| (name, format!("{cases}::{variant}")))
        })
        .collect()
}

/// 行の初めの空白の数。
fn indent(line: &str) -> usize {
    line.len().saturating_sub(line.trim_start().len())
}

/// 止める所の使い方が、名指した関数の項目にある。
fn case_owners(repo: &Repo, report: &mut Report) {
    let entries = ledger(repo, report);
    // 同じ名前の関数が二つの DLL にあれば (IStream::Release など)、どちらかの項目にあればよい。
    let mut listed: BTreeMap<&str, Vec<&String>> = BTreeMap::new();
    for (_, api) in &entries {
        listed.entry(api.name.as_str()).or_default().extend(&api.unsupported);
    }
    for (path, text) in repo.under(WIN_DIR, ".rs") {
        if path.ends_with("proofs.rs") || path.ends_with("tests.rs") {
            continue;
        }
        // 今の行に効く `const API` (字下げ、名前)。中括弧がその字下げより外で閉じれば効かない。
        let mut names: Vec<(usize, &str)> = Vec::new();
        for (number, line) in (1..).zip(text.lines()) {
            if line.trim_start().starts_with("//") {
                continue;
            }
            if line.trim_start().starts_with('}') {
                names.retain(|(depth, _)| *depth == 0 || *depth <= indent(line));
            }
            if let Some(name) = declared(line) {
                names.push((indent(line), name));
            }
            for (name, case) in raised(line) {
                let Some(name) = name.or_else(|| names.last().map(|(_, name)| *name)) else { continue };
                if listed.get(name).is_some_and(|cases| !cases.contains(&&case)) {
                    report.add(path, number, format!("{name} が止まる使い方 {case} が、{APIS_TOML} の {name} の unsupported に無い"));
                }
            }
        }
    }
}

/// 規則 case-owners と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "case-owners",
    kind: crate::Kind::Ledger,
    about: "扱わない使い方で止める所が名指す関数 (文字列か、その関数の const API) の docs/apis.toml の unsupported に、その使い方がある",
    check: case_owners,
    breaks: &[
        // 他の関数の項目に同じ使い方があっても、名指した関数の項目が空なら見つける。
        |repo| {
            repo.edit(APIS_TOML, |text| {
                let Some((head, entry)) = text.split_once("name = \"DefWindowProcA\"\n") else { return text.to_owned() };
                let Some((contract, rest)) = entry.split_once("unsupported = [") else { return text.to_owned() };
                let Some((_, rest)) = rest.split_once("]\n") else { return text.to_owned() };
                format!("{head}name = \"DefWindowProcA\"\n{contract}unsupported = []\n{rest}")
            });
        },
        |repo| repo.append(TITLE_ICONS_RS, "\nfn stop() -> End {\n    unsupported(\"SetEvent\", User32Case::IconHandlesExhausted)\n}"),
        |repo| repo.append(TITLE_ICONS_RS, "\nfn stop() -> End {\n    const API: &str = \"SetEvent\";\n    unsupported(API, User32Case::IconHandlesExhausted)\n}"),
    ],
};
