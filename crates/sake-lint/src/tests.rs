//! 規則の自己試験: 今のリポジトリに違反が無いこと、壊せば必ず検出すること。

use std::path::Path;

use crate::{RULES, Repo, run};

fn repo() -> Repo {
    Repo::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap()
}

#[test]
fn the_repository_is_clean() {
    let findings = run(&repo());
    let shown: Vec<String> =
        findings.iter().map(|f| format!("{}:{}: [{}] {}", f.path, f.line, f.rule, f.message)).collect();
    assert!(findings.is_empty(), "違反がある:\n{}", shown.join("\n"));
}

/// 全ての規則の全ての壊し方を、一つのプロセスのスレッドで分けて確かめる。リポジトリは一度だけ読み、構文木はスレッドごとに使い回す
/// (壊し方を試験に分けると、nextest は試験ごとにプロセスを作り、どのプロセスも全てのファイルを読んで構文木を作り直した。CI で 118 秒)。
#[test]
fn every_rule_detects_each_of_its_breakages() {
    let clean = repo();
    let changed = Changed::read();
    let cases: Vec<(&crate::Rule, usize, fn(&mut Repo))> = RULES
        .iter()
        .flat_map(|rule| {
            assert!(!rule.breaks.is_empty(), "{}: 壊し方が一つも無い規則", rule.id);
            rule.breaks.iter().enumerate().map(move |(at, &breakage)| (rule, at, breakage))
        })
        .collect();
    let missed = crate::shared_out(&cases, |&(rule, at, breakage), trees| undetected(rule, &clean, at, breakage, trees, &changed));
    let missed: Vec<String> = missed.into_iter().flatten().collect();
    assert!(missed.is_empty(), "{}", missed.join("\n"));
}

/// 確かめ直す壊し方の範囲: PR が変えたファイルの一覧 (`SAKE_LINT_CHANGED` のファイル、scripts/ci/affected.py lint が書く)。
/// 無ければ全ての壊し方を確かめる (毎朝の run と手元)。規則の答えを変えるのは、規則のソースと、壊し方が触るファイルだけ。
struct Changed(Option<Vec<String>>);

impl Changed {
    fn read() -> Changed {
        Changed(crate::listed_changes().unwrap())
    }

    /// この変更で `rule` の壊し方 (`clean` を `broken` にする) を確かめ直すか。
    fn concerns(&self, rule: &crate::Rule, clean: &Repo, broken: &Repo) -> bool {
        let Some(changed) = &self.0 else { return true };
        let own = format!("id: \"{}\"", rule.id);
        changed.iter().any(|path| {
            let source = path.starts_with("crates/sake-lint/src/");
            // 規則を書いていないリンターのファイルは、どの規則も使う道具。
            let used = source && (clean.text(path).contains(&own) || !clean.text(path).contains("id: \""));
            used || clean.has(path) != broken.has(path) || clean.text(path) != broken.text(path)
        })
    }
}

/// 変えたファイルに触れる壊し方と、変えた規則の壊し方だけを確かめ直す。
#[test]
fn only_the_breakages_a_change_concerns_are_checked_again() {
    let clean = repo();
    let rule = RULES.iter().find(|rule| rule.id == "ci-queue").unwrap();
    let mut broken = clean.clone();
    broken.append(".github/workflows/ci.yml", "x");
    let concerns = |paths: &[&str]| Changed(Some(paths.iter().map(|&path| path.to_owned()).collect())).concerns(rule, &clean, &broken);
    assert!(Changed(None).concerns(rule, &clean, &broken));
    assert!(concerns(&["docs/tests.txt", ".github/workflows/ci.yml"]));
    assert!(concerns(&["crates/sake-lint/src/ci_queue.rs"]));
    assert!(concerns(&["crates/sake-lint/src/syntax.rs"]));
    assert!(!concerns(&["docs/tests.txt", "crates/sake-lint/src/pins.rs"]));
    assert!(!concerns(&[]));
}

/// `rule` が壊し方 `at` を検出しなければ、その理由。
fn undetected(rule: &crate::Rule, clean: &Repo, at: usize, breakage: fn(&mut Repo), trees: &mut crate::Trees, changed: &Changed) -> Option<String> {
    let mut broken = clean.clone();
    breakage(&mut broken);
    if &broken == clean {
        return Some(format!("{} の壊し方 {at} が何も変えていない (置き換える文字列が無くなった)", rule.id));
    }
    if !changed.concerns(rule, clean, &broken) {
        return None;
    }
    let findings = crate::check_reusing(rule, &broken, trees);
    if findings.is_empty() {
        return Some(format!("{} が壊し方 {at} を検出しなかった", rule.id));
    }
    // 壊し方が構文を壊しただけなら、規則そのものを確かめたことにならない。
    findings
        .iter()
        .any(|finding| finding.message.contains("読めない"))
        .then(|| format!("{} の壊し方 {at} は読めないファイルを作っただけ: {findings:?}", rule.id))
}

#[test]
fn rule_names_are_unique() {
    for (at, rule) in RULES.iter().enumerate() {
        assert!(RULES.iter().skip(at + 1).all(|other| other.id != rule.id), "{} が二つある", rule.id);
    }
}

/// 本体が同じ行で閉じる関数は一行と数え、次の関数を巻き込まない (入れ子の字下げでも)。
#[test]
fn a_one_line_function_ends_on_its_own_line() {
    let text = "    impl X for Y {\n        fn a(&self) {}\n\n        fn b(&self) {\n            body();\n        }\n    }\n";
    let found = crate::size::functions(text);
    assert_eq!(found, vec![("a".to_owned(), 1, 2), ("b".to_owned(), 3, 4)]);
}
