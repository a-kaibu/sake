//! 規則の種類の約束: 実装の行を文字列で固定する規則 (`Kind::Pin`) を増やさず、誤りが戻らないことを試験で守る。
//!
//! - `pins-frozen`: `Kind::Pin` の規則は docs/lint-pins.txt に凍結したものだけ。行を文字列で切り出す道具
//!   (`pinned::body`・`Report::keeps`) を呼んでよいのは、そこに挙げたファイルだけ。
//! - `guards-tested`: Pin を消した代わりに誤りを捕まえる試験を docs/guards.toml に挙げ、その試験が docs/tests.txt に
//!   ある (docs/tests.txt の試験が実在し、CI で走ったことは test-budget と scripts/ci/test.sh が確かめる)。
//!
//! Pin を消すときは、規則の壊し方 (`breaks`) を製品のコードに当てて、挙げた試験が落ちることを確かめてから消す。

use serde::Deserialize;

use crate::doc::{self, Spanned};
use crate::scope::TESTS_TXT;
use crate::{Repo, Report, Rule};

/// 凍結した Pin の一覧。
pub(crate) const PINS: &str = "docs/lint-pins.txt";
/// 試験で守る約束の台帳。
pub(crate) const GUARDS: &str = "docs/guards.toml";
/// 規則を書くディレクトリ。
const LINT_SRC: &str = "crates/sake-lint/src/";
/// 道具を定めるファイル (定める所は呼び出しに数えない)。
const DEFINERS: [&str; 2] = ["crates/sake-lint/src/lib.rs", "crates/sake-lint/src/pinned.rs"];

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

/// docs/lint-pins.txt の行 (名前、ファイル、行番号)。
fn frozen(repo: &Repo, report: &mut Report) -> Vec<(String, String, usize)> {
    let mut rows = Vec::new();
    let mut last = String::new();
    for (at, line) in (1..).zip(repo.text(PINS).lines()) {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let Some((id, file)) = line.split_once('\t') else {
            report.add(PINS, at, format!("`{line}` は「規則の名前<TAB>ファイル」でない"));
            continue;
        };
        if id <= last.as_str() {
            report.add(PINS, at, format!("`{id}` が名前の順でないか重なる"));
        }
        id.clone_into(&mut last);
        rows.push((id.to_owned(), file.to_owned(), at));
    }
    rows
}

/// 行を文字列で切り出す道具を呼ぶか。
fn calls_pin_tools(text: &str) -> bool {
    text.contains(".keeps(") || text.match_indices("body(").any(|(at, _)| {
        let before = text[..at].chars().next_back();
        !before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') && !text[..at].ends_with("fn ")
    })
}

/// Pin の規則は凍結した一覧のものだけで、行を切り出す道具は一覧のファイルだけが呼ぶ。
pub fn pins_frozen(repo: &Repo, report: &mut Report) {
    let rules = declared(repo);
    let rows = frozen(repo, report);
    for (id, kind, path) in &rules {
        if kind == "Pin" && !rows.iter().any(|(row, _, _)| row == id) {
            report.add(path, 1, format!("Pin の規則 `{id}` を足した: 実装の行を固定する規則は増やさない。型・API・compile-fail の試験・構造の規則か docs/guards.toml の試験で守る"));
        }
    }
    for (id, file, at) in &rows {
        match rules.iter().find(|(rule, _, _)| rule == id) {
            None => report.add(PINS, *at, format!("`{id}` という規則が無い (消した Pin は一覧からも消す)")),
            Some((_, kind, _)) if kind != "Pin" => report.add(PINS, *at, format!("`{id}` は Pin でない (Pin でなくなったら一覧から消す)")),
            Some(_) => {}
        }
        if !repo.has(file) {
            report.add(PINS, *at, format!("`{file}` が無い"));
        }
    }
    for (path, text) in repo.under(LINT_SRC, ".rs") {
        if DEFINERS.contains(&path) || path.ends_with("/tests.rs") || path == "crates/sake-lint/src/pins.rs" {
            continue;
        }
        if calls_pin_tools(text) && !rows.iter().any(|(_, file, _)| file == path) {
            report.add(path, 1, "行を文字列で切り出す道具 (body・keeps) を、凍結した Pin のファイルの外で使った");
        }
    }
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

/// 行 `line` が関数 `name` を宣言するか。`fn` の前には可視性 (`pub`・`pub(..)`) と `const`・`unsafe`・`async` だけを許す
/// (可視性の書き方を並べた表にしない: `pub(in crate::win) const fn` のような組み合わせも見つける)。
fn declares_fn(line: &str, name: &str) -> bool {
    let code = line.trim_start();
    let Some((head, rest)) = code.split_once("fn ") else { return false };
    let mut head = head.trim();
    while !head.is_empty() {
        if let Some(inside) = head.strip_prefix("pub(") {
            let Some((_, after)) = inside.split_once(')') else { return false };
            head = after.trim_start();
            continue;
        }
        let (word, after) = head.split_once(' ').unwrap_or((head, ""));
        if !["pub", "const", "unsafe", "async"].contains(&word) {
            return false;
        }
        head = after.trim_start();
    }
    rest.strip_prefix(name).is_some_and(|after| after.starts_with(['(', '<']))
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
    let declared = repo.text(file).lines().any(|line| declares_fn(line, last));
    if declared { None } else { Some(format!("{file} に fn {last} が無い")) }
}

/// 自己試験: 構造の規則を Pin にする。
fn structure_to_pin(repo: &mut Repo) {
    repo.edit("crates/sake-lint/src/rules.rs", |text| text.replacen("id: \"dup\", kind: crate::Kind::Structure,", "id: \"dup\", kind: crate::Kind::Pin,", 1));
}

/// 自己試験: 一覧から Pin を一つ (注釈でない最初の行を) 落とす。
fn unlisted_pin(repo: &mut Repo) {
    repo.edit(PINS, |text| {
        let first = text.lines().find(|line| !line.starts_with('#') && !line.trim().is_empty()).unwrap_or("");
        text.replacen(&format!("{first}\n"), "", 1)
    });
}

/// 自己試験: 構造の規則のファイルで行を切り出す。
fn body_in_structure(repo: &mut Repo) {
    repo.append("crates/sake-lint/src/size.rs", "fn pinned(text: &str) -> bool { crate::pinned::body(text, \"x\").is_empty() }");
}

/// 自己試験: 一覧に無い規則の名前を残す。
fn stale_row(repo: &mut Repo) {
    repo.edit(PINS, |text| format!("{text}zz-gone\tcrates/sake-lint/src/tickgrid.rs\n"));
}

/// 自己試験: 台帳の試験の名前を docs/tests.txt に無いものにする。
fn missing_test(repo: &mut Repo) {
    repo.edit(GUARDS, |text| format!("{text}\n[[guard]]\nreplaces = \"zz-gone\"\nkeeps = \"x\"\ntests = [\"sake::nothing nothing::here\"]\nfunctions = [\"crates/sake/src/win/kernel32/lstr.rs lstrlen_a\"]\n"));
}

/// 自己試験: 守る関数の名前を変える (台帳を直さずに)。
fn renamed_function(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/lstr.rs", |text| text.replacen("fn lstrcpy_a(", "fn lstrcpy_ansi(", 1).replace("lstrcpy_a)", "lstrcpy_ansi)"));
}

/// 自己試験: 守る関数を書かない約束を足す。
fn no_functions(repo: &mut Repo) {
    repo.edit(GUARDS, |text| format!("{text}\n[[guard]]\nreplaces = \"zz-gone\"\nkeeps = \"x\"\ntests = [\"sake::guests tickcount::the_default_host_matches_windows\"]\nfunctions = []\n"));
}

/// 自己試験: まだある規則を消したことにする。
fn live_rule(repo: &mut Repo) {
    repo.edit(GUARDS, |text| format!("{text}\n[[guard]]\nreplaces = \"dup\"\nkeeps = \"x\"\ntests = [\"sake::guests tickcount::the_default_host_matches_windows\"]\nfunctions = [\"crates/sake/src/win/kernel32/lstr.rs lstrlen_a\"]\n"));
}

/// 規則: Pin の凍結。
pub(crate) const FROZEN_RULE: Rule = Rule {
    id: "pins-frozen",
    kind: crate::Kind::Structure,
    about: "実装の行を文字列で固定する規則 (Kind::Pin) は docs/lint-pins.txt に凍結したものだけで増やさず、行を切り出す道具 (body・keeps) はそのファイルだけが使う",
    check: pins_frozen,
    breaks: &[structure_to_pin, unlisted_pin, body_in_structure, stale_row],
};

/// 規則: 試験で守る約束。
pub(crate) const GUARDS_RULE: Rule = Rule {
    id: "guards-tested",
    kind: crate::Kind::Ledger,
    about: "Pin の規則を消した代わりの約束 (docs/guards.toml) は、消した規則・守る振る舞い・docs/tests.txt にある試験と、製品のコードにある守る関数 (週次の変異試験が当てる) を持つ",
    check: guards_tested,
    breaks: &[missing_test, live_rule, renamed_function, no_functions],
};

#[cfg(test)]
mod tests {
    use super::declares_fn;

    #[test]
    fn a_declaration_is_found_with_any_visibility_and_qualifiers() {
        for line in ["fn woken(", "    pub(in crate::win) const fn woken(outcome: WaitOutcome)", "pub(crate) unsafe fn woken<T>(", "pub const fn woken("] {
            assert!(declares_fn(line, "woken"), "{line}");
        }
        for line in ["    let f = woken(outcome);", "// fn woken(", "fn woken_all(", "    pub fn wake(", "let x = |fn woken(| 0;"] {
            assert!(!declares_fn(line, "woken"), "{line}");
        }
    }
}
