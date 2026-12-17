//! 規則の種類の約束: 実装の行を文字列で固定する規則 (`Kind::Pin`) を増やさず、誤りが戻らないことを試験で守る。
//!
//! - `pins-frozen`: `Kind::Pin` の規則は docs/lint-pins.txt に凍結したものだけ。行を文字列で切り出す道具
//!   (`accel::body`・`Report::keeps`) を呼んでよいのは、そこに挙げたファイルだけ。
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
const DEFINERS: [&str; 2] = ["crates/sake-lint/src/lib.rs", "crates/sake-lint/src/accel.rs"];

/// 規則の宣言から読んだ名前と種類。
fn declared(repo: &Repo) -> Vec<(String, String, String)> {
    let mut found = Vec::new();
    for (path, text) in repo.under(LINT_SRC, ".rs") {
        let mut rest = text;
        while let Some(at) = rest.find("id: \"") {
            let after = &rest[at + 5..];
            let Some(end) = after.find('"') else { break };
            let id = &after[..end];
            let tail = after[end + 1..].trim_start_matches([',', ' ', '\n', '\r']);
            if let Some(kind) = tail.strip_prefix("kind: crate::Kind::") {
                let kind: String = kind.chars().take_while(char::is_ascii_alphanumeric).collect();
                found.push((id.to_owned(), kind, path.to_owned()));
            }
            rest = &after[end..];
        }
    }
    found
}

/// docs/lint-pins.txt の行 (名前、ファイル、行番号)。
fn frozen(repo: &Repo, report: &mut Report) -> Vec<(String, String, usize)> {
    let mut rows = Vec::new();
    let mut last = String::new();
    for (index, line) in repo.text(PINS).lines().enumerate() {
        let at = index + 1;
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
        last = id.to_owned();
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
    }
}

/// 自己試験: 構造の規則を Pin にする。
fn structure_to_pin(repo: &mut Repo) {
    repo.edit("crates/sake-lint/src/rules.rs", |text| text.replacen("id: \"dup\", kind: crate::Kind::Structure,", "id: \"dup\", kind: crate::Kind::Pin,", 1));
}

/// 自己試験: 一覧から Pin を一つ落とす。
fn unlisted_pin(repo: &mut Repo) {
    repo.edit(PINS, |text| text.replacen("tick-grid\tcrates/sake-lint/src/tickgrid.rs\n", "", 1));
}

/// 自己試験: 構造の規則のファイルで行を切り出す。
fn body_in_structure(repo: &mut Repo) {
    repo.append("crates/sake-lint/src/size.rs", "fn pinned(text: &str) -> bool { crate::accel::body(text, \"x\").is_empty() }");
}

/// 自己試験: 一覧に無い規則の名前を残す。
fn stale_row(repo: &mut Repo) {
    repo.edit(PINS, |text| format!("{text}zz-gone\tcrates/sake-lint/src/tickgrid.rs\n"));
}

/// 自己試験: 台帳の試験の名前を docs/tests.txt に無いものにする。
fn missing_test(repo: &mut Repo) {
    repo.edit(GUARDS, |text| format!("{text}\n[[guard]]\nreplaces = \"zz-gone\"\nkeeps = \"x\"\ntests = [\"sake::nothing nothing::here\"]\n"));
}

/// 自己試験: まだある規則を消したことにする。
fn live_rule(repo: &mut Repo) {
    repo.edit(GUARDS, |text| format!("{text}\n[[guard]]\nreplaces = \"dup\"\nkeeps = \"x\"\ntests = [\"sake::tickcount tickcount::the_default_host_matches_windows\"]\n"));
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
    about: "Pin の規則を消した代わりの約束 (docs/guards.toml) は、消した規則・守る振る舞い・docs/tests.txt にある試験を持つ",
    check: guards_tested,
    breaks: &[missing_test, live_rule],
};
