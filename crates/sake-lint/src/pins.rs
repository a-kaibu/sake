//! 試験で守る約束: 実装の行を文字列で固定していた規則 (Pin) を消した代わりに、誤りが戻らないことを試験で守る。
//!
//! - `guards-tested`: 消した規則の代わりに誤りを捕まえる試験を docs/guards.toml に挙げ、その試験が docs/tests.txt に
//!   ある (docs/tests.txt の試験が実在し、CI で走ったことは test-budget と scripts/ci/test.sh が確かめる)。
//!
//! Pin は全て型・API・構造の規則・試験へ移して消した。規則の種類 ([`crate::Kind`]) に Pin は無く、行を文字列で
//! 切り出す道具も無いので、行を固定する規則は書けない。

use serde::Deserialize;

use crate::doc::{self, Spanned};
use crate::scope::TESTS_TXT;
use crate::{Repo, Report, Rule};

/// 試験で守る約束の台帳。
pub(crate) const GUARDS: &str = "docs/guards.toml";
/// 規則を書くディレクトリ。
const LINT_SRC: &str = "crates/sake-lint/src/";
/// 規則の宣言から読んだ名前と種類。
fn declared(repo: &Repo) -> Vec<(String, String, String)> {
    let mut found = Vec::new();
    for (path, text) in repo.under(LINT_SRC, ".rs") {
        for after in text.split("id: \"").skip(1) {
            let Some((id, tail)) = after.split_once('"') else { continue };
            let tail = tail.trim_start_matches([',', ' ', '\n', '\r']);
            if let Some(kind) = tail.strip_prefix("kind: crate::Kind::") {
                let kind: String = kind.chars().take_while(char::is_ascii_alphanumeric).collect();
                found.push((id.to_owned(), kind, path.to_owned()));
            }
        }
    }
    found
}

/// 台帳の一つの約束。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Guard {
    /// 消した Pin の規則の名前。
    replaces: String,
    /// 守る振る舞い。
    keeps: String,
    /// 壊すと落ちる試験 (docs/tests.txt の名前)。
    tests: Vec<String>,
    /// 守る振る舞いを実装する関数 (`ファイル 関数`)。週次の変異試験がその関数の全ての変異を当てる。
    functions: Vec<String>,
}

/// 台帳の全体。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Guards {
    #[serde(default)]
    guard: Vec<Spanned<Guard>>,
}

/// 試験で守る約束は、どれも消した規則の名前・振る舞い・docs/tests.txt にある試験を持つ。
pub fn guards_tested(repo: &Repo, report: &mut Report) {
    let Some(ledger) = doc::load::<Guards>(repo, GUARDS, report) else { return };
    let rules = declared(repo);
    let listed: Vec<&str> = repo.text(TESTS_TXT).lines().collect();
    let mut seen: Vec<&str> = Vec::new();
    for entry in &ledger.value.guard {
        let at = ledger.line(entry);
        let guard = entry.get_ref();
        if rules.iter().any(|(id, _, _)| *id == guard.replaces) {
            report.add(GUARDS, at, format!("`{}` はまだ規則にある (試験へ移したら規則を消す)", guard.replaces));
        }
        if seen.contains(&guard.replaces.as_str()) {
            report.add(GUARDS, at, format!("`{}` が二度ある", guard.replaces));
        }
        seen.push(&guard.replaces);
        if guard.keeps.trim().is_empty() {
            report.add(GUARDS, at, "守る振る舞い (keeps) が無い");
        }
        if guard.tests.is_empty() {
            report.add(GUARDS, at, "試験 (tests) が無い");
        }
        for test in &guard.tests {
            if !listed.contains(&test.as_str()) {
                report.add(GUARDS, at, format!("試験 `{test}` が docs/tests.txt に無い"));
            }
        }
        if guard.functions.is_empty() {
            report.add(GUARDS, at, "守る関数 (functions) が無い (週次の変異試験が当てる所が無い)");
        }
        for spec in &guard.functions {
            if let Some(why) = missing_function(repo, spec) {
                report.add(GUARDS, at, format!("守る関数 `{spec}`: {why}"));
            }
        }
    }
}

/// 守る関数 `ファイル 関数` (関数は cargo-mutants の名前の書き方、`型::名前` か `<impl T for U>::名前`) が
/// 製品のコードにあるか。無ければ理由。名前を変えたり動かしたりしたら、同じ PR で台帳を直させる。
fn missing_function(repo: &Repo, spec: &str) -> Option<String> {
    let Some((file, name)) = spec.split_once(' ') else { return Some("`ファイル 関数` の形でない".to_owned()) };
    if !file.starts_with("crates/") || !std::path::Path::new(file)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("rs")) || !repo.has(file) {
        return Some(format!("{file} が無い"));
    }
    let last = name.rsplit("::").next().unwrap_or(name);
    let declared = repo.text(file).lines().any(|line| {
        let code = without_visibility(line.trim_start());
        let code = code.strip_prefix("const ").unwrap_or(code);
        code.strip_prefix("fn ").and_then(|rest| rest.strip_prefix(last)).is_some_and(|after| after.starts_with(['(', '<']))
    });
    if declared { None } else { Some(format!("{file} に fn {last} が無い")) }
}

/// 行の初めの可視性 (`pub`・`pub(..)`) を除いた残り。
fn without_visibility(code: &str) -> &str {
    let Some(rest) = code.strip_prefix("pub") else { return code };
    let rest = match rest.strip_prefix('(') {
        Some(inside) => inside.split_once(')').map_or(rest, |(_, after)| after),
        None => rest,
    };
    rest.strip_prefix(' ').unwrap_or(code)
}

/// 自己試験: 台帳の試験の名前を docs/tests.txt に無いものにする。
fn missing_test(repo: &mut Repo) {
    repo.edit(GUARDS, |text| format!("{text}\n[[guard]]\nreplaces = \"zz-gone\"\nkeeps = \"x\"\ntests = [\"sake::nothing nothing::here\"]\nfunctions = [\"crates/sake/src/win/kernel32/lstr.rs lstrlen_a\"]\n"));
}

/// 自己試験: 守る関数の名前を変える (台帳を直さずに)。
fn renamed_function(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/lstr.rs", |text| text.replacen("fn lstrcpy_a(", "fn lstrcpy_ansi(", 1).replace("lstrcpy_a)", "lstrcpy_ansi)"));
}

/// 自己試験: 可視性を絞った守る関数の名前を変える (台帳を直さずに)。
fn renamed_scoped_function(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user32/menu/rect.rs", |text| text.replacen("pub(in crate::win::user32) fn relaid(", "pub(in crate::win::user32) fn relaid_again(", 1));
}

/// 自己試験: 守る関数を書かない約束を足す。
fn no_functions(repo: &mut Repo) {
    repo.edit(GUARDS, |text| format!("{text}\n[[guard]]\nreplaces = \"zz-gone\"\nkeeps = \"x\"\ntests = [\"sake::guests tickcount::the_default_host_matches_windows\"]\nfunctions = []\n"));
}

/// 自己試験: まだある規則を消したことにする。
fn live_rule(repo: &mut Repo) {
    repo.edit(GUARDS, |text| format!("{text}\n[[guard]]\nreplaces = \"dup\"\nkeeps = \"x\"\ntests = [\"sake::guests tickcount::the_default_host_matches_windows\"]\nfunctions = [\"crates/sake/src/win/kernel32/lstr.rs lstrlen_a\"]\n"));
}

/// 規則: 試験で守る約束。
pub(crate) const GUARDS_RULE: Rule = Rule {
    id: "guards-tested",
    kind: crate::Kind::Ledger,
    about: "Pin の規則を消した代わりの約束 (docs/guards.toml) は、消した規則・守る振る舞い・docs/tests.txt にある試験と、製品のコードにある守る関数 (週次の変異試験が当てる) を持つ",
    check: guards_tested,
    breaks: &[missing_test, live_rule, renamed_function, renamed_scoped_function, no_functions],
};
