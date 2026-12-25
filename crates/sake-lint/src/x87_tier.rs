//! 最適化の段の x87 の f64 の計算は、必ず番人 (`x87_guard`) を通す。
//!
//! f64 の形のブロックは 53 ビットか 24 ビットの精度で計算する。Wasm の f64 の命令は 53 ビットへしか丸めないので、24 ビットの精度では
//! 番人が結果を 24 ビットへ丸め直し、範囲の外と二度の丸めで変わりうる値で抜ける。番人を通さない結果は、Direct3D 9 が 24 ビットの精度に
//! した体験版 (e155) でだけ下位のビットがずれ、53 ビットの精度の試験では見つからない。

use crate::{Repo, Report, Rule};

/// x87 の計算の部品。
const CALC: &str = "crates/sake-wasm/src/tier/effect/x87/calc.rs";
/// 最適化の段の x87 の命令の翻訳。
const SCOPE: &str = "crates/sake-wasm/src/tier/effect/x87";
/// 丸めの要る f64 の命令。
const ROUNDED: [&str; 5] = ["Instruction::F64Add", "Instruction::F64Sub", "Instruction::F64Mul", "Instruction::F64Div", "Instruction::F64Sqrt"];
/// 番人の呼び出し。
const GUARDED: &str = "self.x87_guard(";

/// 丸めの要る f64 の命令を書く関数は、結果の番人を呼ぶ。計算の部品の他のファイルは書かない。
fn guarded(repo: &Repo, report: &mut Report) {
    for (path, line, code) in repo.code_lines(SCOPE, &[CALC]) {
        if ROUNDED.iter().any(|name| code.contains(name)) {
            report.add(path, line, "x87 の丸めの要る f64 の計算を計算の部品 (calc.rs) の外で書いている: 24 ビットの精度の丸め直しと範囲の番人を通らない".to_owned());
        }
    }
    let mut line = 1usize;
    for function in repo.text(CALC).split_inclusive("\n    }\n") {
        if ROUNDED.iter().any(|name| function.contains(name)) && !function.contains(GUARDED) {
            report.add(CALC, line, format!("x87 の丸めの要る f64 の計算の結果が番人 (`{GUARDED}`) を通らない: 24 ビットの精度で 53 ビットの値が残る"));
        }
        line = line.saturating_add(function.lines().count());
    }
}

/// 自己試験: 四則の結果の番人を外す。
fn arithmetic_unguarded(repo: &mut Repo) {
    repo.edit(CALC, |text| text.replace("        self.x87_guard(value, &[first, second], zero, before, step);\n", ""));
}

/// 自己試験: 平方根の結果の番人を外す。
fn root_unguarded(repo: &mut Repo) {
    repo.edit(CALC, |text| text.replace("                self.x87_guard(value, &[a], ZeroFrom::Any, before, step);\n", ""));
}

/// 自己試験: 命令の翻訳で直に足す。
fn added_elsewhere(repo: &mut Repo) {
    repo.append("crates/sake-wasm/src/tier/effect/x87.rs", "impl Tier<'_> { fn sum(&mut self) { self.op(Instruction::F64Add); } }");
}

/// 規則 x87-guarded と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "x87-guarded",
    kind: crate::Kind::Structure,
    about: "最適化の段の x87 の丸めの要る f64 の計算 (四則と平方根) は、計算の部品 (tier/effect/x87/calc.rs) だけが書き、結果を番人 x87_guard (24 ビットの精度への丸め直しと範囲の確かめ) に通す",
    check: guarded,
    breaks: &[arithmetic_unguarded, root_unguarded, added_elsewhere],
};
