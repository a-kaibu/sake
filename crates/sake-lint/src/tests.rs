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
#[test]
fn every_rule_detects_each_of_its_breakages() {
    let clean = repo();
    crate::each_in_parallel(RULES, |_, rule| breakages_are_detected(rule, &clean));
}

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
