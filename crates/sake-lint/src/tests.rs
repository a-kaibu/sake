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

/// 確かめ直す壊し方の範囲: PR が変えたファイルと、変えた規則 (`rule:名前`) の一覧 (`SAKE_LINT_CHANGED` のファイル、
/// scripts/ci/affected.py lint が書く)。無ければ全ての壊し方を確かめる (毎朝の run と手元)。
struct Changed(Option<Vec<String>>);

/// 規則を書いたファイルの、規則の名前の欄。
const ID: &str = "id: \"";

impl Changed {
    fn read() -> Changed {
        Changed(crate::listed_changes().unwrap())
    }

    /// この変更で `rule` の `at` 番目の壊し方 (`clean` を `broken` にする) を確かめ直すか。
    ///
    /// 規則そのものか、規則が名指しする道具を変えたら全ての壊し方を、他の道具 (どの規則も使いうる) を変えたら初めの一つを確かめ直す。
    /// 規則を足す PR はどれも一覧と道具に触るので、全ての壊し方に広げると、遅い機械で時間の上限を超える (PR 212・285)。
    fn concerns(&self, rule: &crate::Rule, at: usize, clean: &Repo, broken: &Repo) -> bool {
        let Some(changed) = &self.0 else { return true };
        let (home, body) = written(clean, rule);
        changed.iter().any(|path| {
            if let Some(id) = path.strip_prefix("rule:") {
                return id == rule.id;
            }
            // 製品のソースは、壊し方が今も中身を変えること ([`undetected`] が全ての壊し方で見る) までにする。変えた製品のファイルの数だけ
            // 契約の規則が全ての関数を調べ直し、大きい PR のこの試験が 80〜90 秒かかった (PR 193)。検出することは毎朝の run が確かめる。
            if path.starts_with("crates/") && !path.starts_with(SOURCES) && Path::new(path).extension().is_some_and(|kind| kind == "rs") {
                return false;
            }
            if clean.has(path) != broken.has(path) || clean.text(path) != broken.text(path) {
                return true;
            }
            let Some(module) = path.strip_prefix(SOURCES).and_then(|inside| inside.strip_suffix(".rs")) else { return false };
            // 規則を一つだけ書いたファイルは、その規則のもの。
            if clean.text(path).matches(ID).count() == 1 {
                return *path == home;
            }
            let named = module.split('/').any(|part| body.contains(&format!("{part}::")));
            // 別のファイルに分けた、その規則の部品。
            let part = home.strip_suffix(".rs").is_some_and(|root| path.starts_with(&format!("{root}/")));
            named || part || at == 0
        })
    }
}

/// リンターのソースの置き場。
const SOURCES: &str = "crates/sake-lint/src/";

/// `rule` を書いたファイルと、その中の規則の本文 (次の規則まで。規則が一つのファイルは全て)。
fn written<'a>(repo: &'a Repo, rule: &crate::Rule) -> (&'a str, &'a str) {
    let own = format!("{ID}{}\"", rule.id);
    let found = repo.under(SOURCES, ".rs").find_map(|(path, text)| {
        let (_, after) = text.split_once(&own)?;
        let alone = text.matches(ID).count() == 1;
        Some((path, if alone { text } else { after.split(ID).next().unwrap_or(after) }))
    });
    found.unwrap_or_else(|| panic!("{} を書いたファイルが無い", rule.id))
}

/// 変えたファイルに触れる壊し方と、変えた規則の壊し方だけを確かめ直す。
#[test]
fn only_the_breakages_a_change_concerns_are_checked_again() {
    let clean = repo();
    let find = |id: &str| RULES.iter().find(|rule| rule.id == id).unwrap();
    let mut broken = clean.clone();
    broken.append(".github/workflows/ci.yml", "x");
    let concerns = |id: &str, at: usize, paths: &[&str]| Changed(Some(paths.iter().map(|&path| path.to_owned()).collect())).concerns(find(id), at, &clean, &broken);
    assert!(Changed(None).concerns(find("ci-queue"), 1, &clean, &broken));
    assert!(concerns("ci-queue", 1, &["docs/tests.txt", ".github/workflows/ci.yml"]));
    assert!(concerns("ci-queue", 1, &["crates/sake-lint/src/ci_queue.rs"]));
    assert!(!concerns("ci-queue", 0, &["docs/tests.txt", "crates/sake-lint/src/pixel_masks.rs"]));
    assert!(!concerns("ci-queue", 0, &[]));
    // どの規則も使いうる道具は、規則ごとに初めの一つ。
    assert!(concerns("ci-queue", 0, &["crates/sake-lint/src/lib.rs"]));
    assert!(!concerns("ci-queue", 1, &["crates/sake-lint/src/lib.rs"]));
    // 規則の部品と、規則の一覧の中の一つの規則と、その規則が名指しする道具。
    assert!(concerns("flux-ice", 1, &["crates/sake-lint/src/flux_ice/guards.rs"]));
    assert!(concerns("evidence-marks", 1, &["crates/sake-lint/src/marks.rs"]));
    assert!(!concerns("dup", 1, &["crates/sake-lint/src/marks.rs"]));
    assert!(concerns("dup", 1, &["rule:dup"]));
    assert!(!concerns("evidence-marks", 0, &["rule:dup"]));
    // 製品のソースを変えただけでは、それを壊す壊し方も確かめ直さない。
    let mut product = clean.clone();
    product.append("crates/sake-cpu/src/alu.rs", "x");
    let source = |paths: &[&str]| Changed(Some(paths.iter().map(|&path| path.to_owned()).collect())).concerns(find("evidence-marks"), 1, &clean, &product);
    assert!(!source(&["crates/sake-cpu/src/alu.rs"]));
    assert!(source(&["crates/sake-cpu/src/alu.rs", "rule:evidence-marks"]));
}

/// `rule` が壊し方 `at` を検出しなければ、その理由。
fn undetected(rule: &crate::Rule, clean: &Repo, at: usize, breakage: fn(&mut Repo), trees: &mut crate::Trees, changed: &Changed) -> Option<String> {
    let mut broken = clean.clone();
    breakage(&mut broken);
    if &broken == clean {
        return Some(format!("{} の壊し方 {at} が何も変えていない (置き換える文字列が無くなった)", rule.id));
    }
    if !changed.concerns(rule, at, clean, &broken) {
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
