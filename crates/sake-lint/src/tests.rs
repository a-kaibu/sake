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

/// 規則ごとに別のスレッドで壊して確かめる (全ての壊し方を一つずつ順に回すと CI の 30 秒を超える)。
/// 壊し方の多い contracts は別の試験にする (一つの試験にまとめると CI で 30 秒を超えた、2026-12-02)。残りの規則は
/// 並びの偶数番目と奇数番目の二つの試験に分ける (一つでは全ての試験と並べて 30 秒を超えた、2026-12-06)。
#[test]
fn every_rule_detects_each_of_its_breakages_in_half_0() {
    rule_breakages_are_detected(0);
}

/// 残りの規則の奇数番目 ([`every_rule_detects_each_of_its_breakages_in_half_0`] の続き)。
#[test]
fn every_rule_detects_each_of_its_breakages_in_half_1() {
    rule_breakages_are_detected(1);
}

/// contracts を除く規則の並びの、2 で割った余りが `half` の番目の規則の壊し方を確かめる。
fn rule_breakages_are_detected(half: usize) {
    let clean = repo();
    let rules: Vec<&crate::Rule> = RULES.iter().filter(|rule| rule.id != CONTRACTS).enumerate().filter(|(at, _)| at % 2 == half).map(|(_, rule)| rule).collect();
    crate::each_in_parallel(&rules, |_, rule| breakages_are_detected(rule, &clean));
}

/// 規則 contracts の壊し方の 1 つ目の四半分 ([`every_rule_detects_each_of_its_breakages_in_half_0`] から分けたもの。半分ずつでは
/// CI の 30 秒を超えた)。
#[test]
fn the_contracts_rule_detects_the_first_quarter_of_its_breakages() {
    contract_breakages_are_detected(0);
}

/// 規則 contracts の壊し方の 2 つ目の四半分。
#[test]
fn the_contracts_rule_detects_the_second_quarter_of_its_breakages() {
    contract_breakages_are_detected(1);
}

/// 規則 contracts の壊し方の 3 つ目の四半分。
#[test]
fn the_contracts_rule_detects_the_third_quarter_of_its_breakages() {
    contract_breakages_are_detected(2);
}

/// 規則 contracts の壊し方の 4 つ目の四半分。
#[test]
fn the_contracts_rule_detects_the_fourth_quarter_of_its_breakages() {
    contract_breakages_are_detected(3);
}

/// 壊し方の一覧を分ける数。
const QUARTERS: usize = 4;

fn contract_breakages_are_detected(quarter: usize) {
    let clean = repo();
    let found: Vec<&crate::Rule> = RULES.iter().filter(|rule| rule.id == CONTRACTS).collect();
    assert_eq!(found.len(), 1, "規則 {CONTRACTS} が一つだけ無い");
    for rule in found {
        let size = rule.breaks.len().div_ceil(QUARTERS);
        let offset = size.saturating_mul(quarter).min(rule.breaks.len());
        let breaks = &rule.breaks[offset..offset.saturating_add(size).min(rule.breaks.len())];
        crate::each_in_groups(breaks, |group| {
            let mut trees = crate::Trees::new();
            for &(at, breakage) in group {
                breakage_is_detected(rule, &clean, offset.saturating_add(at), *breakage, &mut trees);
            }
        });
    }
}

/// 別の試験で確かめる、壊し方の多い規則。
const CONTRACTS: &str = "contracts";

fn breakages_are_detected(rule: &crate::Rule, clean: &Repo) {
    assert!(!rule.breaks.is_empty(), "{}: 壊し方が一つも無い規則は、検出できるか分からない", rule.id);
    // 壊し方を CPU の数の組に分け、組ごとに別のスレッドで順に確かめる (contracts は壊し方が 40 を超え、一つの
    // スレッドで順に回すと CI の 30 秒を超える)。同じ組の壊し方は、変わらないファイルの構文木を読み直さない。
    crate::each_in_groups(rule.breaks, |group| {
        let mut trees = crate::Trees::new();
        for &(at, breakage) in group {
            breakage_is_detected(rule, clean, at, *breakage, &mut trees);
        }
    });
}

fn breakage_is_detected(rule: &crate::Rule, clean: &Repo, at: usize, breakage: fn(&mut Repo), trees: &mut crate::Trees) {
    let mut broken = clean.clone();
    breakage(&mut broken);
    assert_ne!(&broken, clean, "{} の壊し方 {at} が何も変えていない (置き換える文字列が無くなった)", rule.id);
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
