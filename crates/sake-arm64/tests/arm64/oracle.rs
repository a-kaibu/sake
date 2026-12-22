//! Arm の公式の擬似コードから作られた Sail のモデルの答え (model.txt) と、参照実行器の答えを比べる。
//!
//! 答えは checks/arm64-oracle が記録する。夜間の CI は、同じ道具で毎日違う語と状態を、モデルとじかに比べる。

use sake_arm64::Vreg;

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

/// モデルは 8 ビットの要素の ADDV に答えない。その答えは、モデルと比べてある UADDLV の答えの下位 8 ビットである。
#[test]
fn byte_sums_are_the_low_bits_of_the_widening_sums() {
    let result = Vreg::new(0);
    for whole in [0, 1 << 30] {
        for source in 0..32 {
            for seed in 0..16 {
                let start = Machine::start(0x0E31_B800 | whole | source << 5, seed);
                let (end, exit) = start.clone().step();
                assert_eq!(exit, Ok(()));
                // 同じ始めの状態で、語だけを UADDLV に替える。
                let (wide, exit) = Machine { word: 0x2E30_3800 | whole | source << 5, ..start }.step();
                assert_eq!(exit, Ok(()));
                assert_eq!(end.cpu.vector(result), wide.cpu.vector(result) & 0xFF, "V{source} 種 {seed}");
            }
        }
    }
}
