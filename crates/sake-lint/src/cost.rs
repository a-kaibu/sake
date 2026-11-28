//! 翻訳器の手間の約束 (docs/measurements.md「翻訳器の確保を減らす」)。
//!
//! - 書き出し途中の関数の本体は、命令の値の列 (`Vec<Instruction>`) を作らず、足すたびに符号にする
//!   (sake-wasm の `Body`)。命令の値の列は一つ数十バイトで、伸ばす確保と写しと最後の符号化が翻訳の
//!   時間の大きな部分だった。
//! - 最適化の段は命令ごとに実行量を確かめて抜け道を作らない。周の初めに周の全ての命令の分の実行量を
//!   確かめ、足りなければ周の入口へ戻す (`Code::Short`)。命令ごとの抜け道は状態を書き戻すコードを
//!   命令の数だけ写し、Wasm と翻訳の手間の半分近くを占めた。
//! - 簡約の共有の表は木の表 (`BTreeMap`) ではなくハッシュ表 (`Seen`)。木の表の比較と確保が簡約の
//!   時間の半分近くだった。

use crate::{Repo, Report, Rule};

const WASM: &str = "crates/sake-wasm/src/";
const BODY: &str = "crates/sake-wasm/src/body.rs";
const SIMPLIFY: &str = "crates/sake-ssa/src/simplify.rs";
const TIER: &str = "crates/sake-wasm/src/tier.rs";
/// 守る約束 (行の断片) と、外したときに起きること。
const KEEPS: [(&str, &str, &str); 1] = [
    (TIER, "    tier.op(Instruction::I64LtU);\n    tier.short_if();\n", "最適化の段が周の初めに実行量を確かめない"),
];

/// 命令の値の列を作らず、簡約は木の表を使わない。
fn translator_cost(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under(WASM, ".rs") {
        if path == BODY {
            continue;
        }
        for (at, line) in text.lines().enumerate() {
            if line.contains("Vec<Instruction") {
                report.add(path, at.saturating_add(1), "命令の値の列を作っている。Body に足して、その場で符号にする");
            }
        }
    }
    for (at, line) in repo.text(SIMPLIFY).lines().enumerate() {
        if line.contains("BTreeMap") {
            report.add(SIMPLIFY, at.saturating_add(1), "簡約が木の表を使っている。共有の表は Seen (ハッシュ表)");
        }
    }
    for (path, keep, why) in KEEPS {
        if !repo.text(path).contains(keep) {
            report.add(path, 1, format!("`{keep}` が無い: {why}"));
        }
    }
    for (at, line) in repo.text(TIER).lines().enumerate() {
        if line.contains("Code::Budget") {
            report.add(TIER, at.saturating_add(1), "最適化の段が命令ごとの実行量の抜け道を作っている。周の初めに確かめて Code::Short で戻す");
        }
    }
    if !repo.text(SIMPLIFY).contains("    seen: Seen,") {
        report.add(SIMPLIFY, 1, "簡約の共有の表が Seen でない");
    }
}

/// 自己試験: 最適化の段が命令の値の列を作る。
fn instruction_list(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/tier.rs", |text| text.replacen("    code: Body,", "    code: Vec<Instruction<'static>>,", 1));
}

/// 自己試験: 簡約が木の表に戻る。
fn tree_table(repo: &mut Repo) {
    repo.edit(SIMPLIFY, |text| text.replacen("    seen: Seen,", "    seen: alloc::collections::BTreeMap<Node, Value>,", 1));
}

/// 自己試験: 命令ごとに実行量を確かめて抜ける。
fn budget_per_step(repo: &mut Repo) {
    repo.edit(TIER, |text| text.replacen("        for k in step.first..step.end {", "        tier.op(Instruction::LocalGet(0));\n        tier.exit_if(before, index, Code::Budget);\n        for k in step.first..step.end {", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "translator-cost",
    about: "翻訳器は命令の値の列を作らず関数の本体へその場で符号にし、簡約の共有の表はハッシュ表を使う。最適化の段は周の初めに実行量を確かめる",
    check: translator_cost,
    breaks: &[instruction_list, tree_table, budget_per_step],
};
