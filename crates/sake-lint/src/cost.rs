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
//! - ブロックの module の頭 (型・import・関数・export の section) は翻訳器が一度だけ作る (sake-wasm の
//!   `Head`)。ブロックごとに作り直すと一つの module に三万命令ほどかかった。ブロックの module を作る
//!   所 (emit.rs・emit/wrap.rs・tier.rs) は section を組み立てない。
//! - 重複ロードの削減が読み出しを一つも除かなければ、簡約し直さない (簡約は二度しても同じ)。
//! - 最適化の段のブロックはメモリの読み書きの関数だけを import する (`Imports::Memory`)。演算はその場の
//!   Wasm の命令で計算するので、他の import は module を大きくし、V8 の Instance を重くするだけ。
//!   最適化の段が `Import::Load`・`Import::Store` の他を呼ばないことは jit-tier が確かめる。
//! - 最適化の段は、一度だけ使う値と定数を局所変数に置かず、使う所で式のまま書く (`inlined`)。
//! - 頁の世代の対応と保護は、頁が一つの実体の区間に見えていれば頁ごとの識別 (`MapId::Page`) にする。
//!   アドレス空間の世代にすると、ヒープの確保のたびに全てのブロックを訳し直す (headless で訳した
//!   ブロックの 8 割を捨てていた)。

//!
//! 書いた形でしか守れない約束 (作ってはならない型・呼んではならない関数) だけをここで確かめる。数で守れる
//! 約束 (二度目の簡約をしない、無変更のブロックを複製しない、頁の世代で訳し直さない、最適化の段の import と
//! 一度だけ使う値) は、特定の行の書き方を固定せず、sake-bench の性能契約 (crates/sake-bench/src/contracts.rs)
//! と数のゲート (変更前と比べる) が確かめる (レビュー ada52fb7 §4)。

use crate::{Repo, Report, Rule};

const WASM: &str = "crates/sake-wasm/src/";
const BODY: &str = "crates/sake-wasm/src/body.rs";
const SIMPLIFY: &str = "crates/sake-ssa/src/simplify.rs";
/// 最適化の段 (tier.rs と tier/ の下)。
const TIER: &str = "crates/sake-wasm/src/tier";
/// 最適化の段が命令ごとの作用を書く所。
const STEPS: &str = "crates/sake-wasm/src/tier/sketch.rs";
const EMIT: &str = "crates/sake-wasm/src/emit.rs";
const WRAP: &str = "crates/sake-wasm/src/emit/wrap.rs";
/// ブロックの module を作る所で組み立ててはならない section。
const SECTIONS: [&str; 4] = ["TypeSection::new", "ImportSection::new", "ExportSection::new", "FunctionSection::new"];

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
    for (path, text) in repo.under(TIER, ".rs") {
        for (at, line) in text.lines().enumerate() {
            if line.contains("Code::Budget") {
                report.add(path, at.saturating_add(1), "最適化の段が命令ごとの実行量の抜け道を作っている。ブロックの初めに確かめて Code::Short で戻す");
            }
        }
    }
    let heads = [EMIT, WRAP].into_iter().map(|path| (path, repo.text(path)));
    for (path, text) in heads.chain(repo.under(TIER, ".rs")) {
        for (at, line) in text.lines().enumerate() {
            if SECTIONS.iter().any(|section| line.contains(section)) {
                report.add(path, at.saturating_add(1), "ブロックごとに module の頭の section を組み立てている。翻訳器が一度だけ作る Head を使う");
            }
        }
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
    repo.edit(STEPS, |text| text.replacen("            for k in step.range() {", "            self.op(Instruction::LocalGet(0));\n            self.exit_if(before, index, Code::Budget);\n            for k in step.range() {", 1));
}

/// 自己試験: ブロックごとに module の頭を組み立てる。
fn head_per_block(repo: &mut Repo) {
    repo.edit(WRAP, |text| text.replacen("    let code_len = u64::try_from(code.len()).unwrap_or(u64::MAX);\n", "    let _types = TypeSection::new();\n    let code_len = u64::try_from(code.len()).unwrap_or(u64::MAX);\n", 1));
}






/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "translator-cost",
    kind: crate::Kind::Structure,
    about: "翻訳器は命令の値の列を作らず関数の本体へその場で符号にし、簡約の共有の表に木の表を使わない。最適化の段は命令ごとの実行量の抜け道を作らない。module の頭の section をブロックごとに組み立てない (書いた形で守る約束。数で守る約束は sake-bench の契約と数のゲート)",
    check: translator_cost,
    breaks: &[instruction_list, tree_table, budget_per_step, head_per_block],
};
