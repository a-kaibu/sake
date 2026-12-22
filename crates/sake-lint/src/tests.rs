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

/// 組の番号ごとの試験と、組の数。組の数は並べた試験の数そのものなので、どの試験も受け持たない組は作れない。
macro_rules! breakage_groups {
    ($(fn $name:ident() { $group:literal })*) => {
        const GROUPS: usize = [$($group),*].len();
        const _: () = {
            let groups: [usize; GROUPS] = [$($group),*];
            let mut at = 0;
            while at < GROUPS {
                assert!(groups[at] == at, "組の番号が 0 から順に並んでいない");
                at += 1;
            }
        };
        $(
            #[test]
            fn $name() {
                rule_breakages_are_detected($group);
            }
        )*
    };
}

// 規則ごとに壊し方の数が違うので、contracts 以外は壊し方を一列にして配る。
breakage_groups! {
    fn every_rule_detects_each_of_its_breakages_in_group_0() { 0 }
    fn every_rule_detects_each_of_its_breakages_in_group_1() { 1 }
    fn every_rule_detects_each_of_its_breakages_in_group_2() { 2 }
    fn every_rule_detects_each_of_its_breakages_in_group_3() { 3 }
    fn every_rule_detects_each_of_its_breakages_in_group_4() { 4 }
    fn every_rule_detects_each_of_its_breakages_in_group_5() { 5 }
    fn every_rule_detects_each_of_its_breakages_in_group_6() { 6 }
    fn every_rule_detects_each_of_its_breakages_in_group_7() { 7 }
    fn every_rule_detects_each_of_its_breakages_in_group_8() { 8 }
    fn every_rule_detects_each_of_its_breakages_in_group_9() { 9 }
    fn every_rule_detects_each_of_its_breakages_in_group_10() { 10 }
    fn every_rule_detects_each_of_its_breakages_in_group_11() { 11 }
    fn every_rule_detects_each_of_its_breakages_in_group_12() { 12 }
    fn every_rule_detects_each_of_its_breakages_in_group_13() { 13 }
    fn every_rule_detects_each_of_its_breakages_in_group_14() { 14 }
    fn every_rule_detects_each_of_its_breakages_in_group_15() { 15 }
}

/// 試験間の並列化は nextest に任せ、同じ試験の全規則で構文木を再利用する。
fn rule_breakages_are_detected(group: usize) {
    let clean = repo();
    let changed = Changed::read();
    let mut trees = crate::Trees::new();
    let cases = RULES.iter().filter(|rule| rule.id != CONTRACTS).flat_map(|rule| {
        assert!(!rule.breaks.is_empty(), "{}: 壊し方が一つも無い規則", rule.id);
        rule.breaks.iter().enumerate().map(move |(at, &breakage)| (rule, at, breakage))
    });
    for (rule, at, breakage) in cases.skip(group).step_by(GROUPS) {
        breakage_is_detected(rule, &clean, at, breakage, &mut trees, &changed);
    }
}

/// contracts の壊し方を配る試験と、組の数 `CONTRACT_GROUPS`。組の数は並べた試験の数そのものなので、受け持つ試験の無い組は
/// 作れない (数を手で合わせると、試験を足し忘れた組の壊し方を誰も確かめない)。
macro_rules! contract_groups {
    ($(fn $name:ident() { $group:literal })*) => {
        const CONTRACT_GROUPS: usize = [$($group),*].len();
        const _: () = {
            let groups: [usize; CONTRACT_GROUPS] = [$($group),*];
            let mut at = 0;
            while at < CONTRACT_GROUPS {
                assert!(groups[at] == at, "組の番号が 0 から順に並んでいない");
                at += 1;
            }
        };
        $(
            #[test]
            fn $name() {
                contract_breakages_are_detected($group);
            }
        )*
    };
}

contract_groups! {
    fn the_contracts_rule_detects_its_breakages_in_group_0() { 0 }
    fn the_contracts_rule_detects_its_breakages_in_group_1() { 1 }
    fn the_contracts_rule_detects_its_breakages_in_group_2() { 2 }
    fn the_contracts_rule_detects_its_breakages_in_group_3() { 3 }
    fn the_contracts_rule_detects_its_breakages_in_group_4() { 4 }
    fn the_contracts_rule_detects_its_breakages_in_group_5() { 5 }
    fn the_contracts_rule_detects_its_breakages_in_group_6() { 6 }
    fn the_contracts_rule_detects_its_breakages_in_group_7() { 7 }
}

/// 並べるのは nextest に任せ、一つの試験は一つの構文木を引き継ぐ (試験の中でも並べると、同じ構文木を CPU の数の二乗だけ作り直した)。
fn contract_breakages_are_detected(group: usize) {
    let clean = repo();
    let changed = Changed::read();
    let mut trees = crate::Trees::new();
    let found: Vec<&crate::Rule> = RULES.iter().filter(|rule| rule.id == CONTRACTS).collect();
    assert_eq!(found.len(), 1, "規則 {CONTRACTS} が一つだけ無い");
    for rule in found {
        assert!(group < rule.breaks.len(), "規則 {CONTRACTS} の壊し方が組 {group} に一つも無い");
        for (at, &breakage) in rule.breaks.iter().enumerate().skip(group).step_by(CONTRACT_GROUPS) {
            breakage_is_detected(rule, &clean, at, breakage, &mut trees, &changed);
        }
    }
}

/// 別の試験で確かめる、壊し方の多い規則。
const CONTRACTS: &str = "contracts";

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
            used || path.starts_with("Cargo.") || clean.has(path) != broken.has(path) || clean.text(path) != broken.text(path)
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

fn breakage_is_detected(rule: &crate::Rule, clean: &Repo, at: usize, breakage: fn(&mut Repo), trees: &mut crate::Trees, changed: &Changed) {
    let mut broken = clean.clone();
    breakage(&mut broken);
    // 失敗時にリポジトリ全体を二度出力しない。
    assert!(&broken != clean, "{} の壊し方 {at} が何も変えていない (置き換える文字列が無くなった)", rule.id);
    if !changed.concerns(rule, clean, &broken) {
        return;
    }
    let findings = crate::check_reusing(rule, &broken, trees);
    assert!(!findings.is_empty(), "{} が壊し方 {at} を検出しなかった", rule.id);
    // 壊し方が構文を壊しただけなら、規則そのものを確かめたことにならない。
    assert!(
        findings.iter().all(|finding| !finding.message.contains("読めない")),
        "{} の壊し方 {at} は読めないファイルを作っただけ: {findings:?}",
        rule.id
    );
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
