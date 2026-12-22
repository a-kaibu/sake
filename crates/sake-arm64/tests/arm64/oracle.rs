//! Arm の公式の擬似コードから作られた Sail のモデルの答え (model.txt) と、参照実行器の答えを比べる。
//!
//! 答えは checks/arm64-oracle が記録する。夜間の CI は、同じ道具で毎日違う語と状態を、モデルとじかに比べる。

use crate::cases::{Machine, changes, stop};

/// 記録した答え。一行は、語・種・止まった理由と変わったもの。
const MODEL: &str = include_str!("model.txt");

#[test]
fn every_recorded_case_matches_the_model_of_arm() {
    let mut wrong = Vec::new();
    let mut count = 0;
    for line in MODEL.lines().filter(|line| !line.starts_with('#')) {
        let (word, rest) = line.split_once(' ').unwrap();
        let (seed, expected) = rest.split_at(rest.find(' ').unwrap_or(rest.len()));
        let start = Machine::start(u32::from_str_radix(word, 16).unwrap(), u64::from_str_radix(seed, 16).unwrap());
        let (end, exit) = start.clone().step();
        let found = format!("{}{}", stop(exit), changes(&start, &end));
        if found != expected {
            wrong.push(format!("{word} {seed}\n  モデル:{expected}\n  sake  :{found}"));
        }
        count += 1;
    }
    assert!(count > 10_000, "記録が {count} 件しか無い");
    assert!(wrong.is_empty(), "{} 件が違う:\n{}", wrong.len(), wrong[..wrong.len().min(20)].join("\n"));
}
