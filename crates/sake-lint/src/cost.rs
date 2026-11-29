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
//!   所 (emit.rs・tier.rs) は section を組み立てない。
//! - 重複ロードの削減が読み出しを一つも除かなければ、簡約し直さない (簡約は二度しても同じ)。
//! - 最適化の段のブロックはメモリの読み書きの関数だけを import する (`Imports::Memory`)。演算はその場の
//!   Wasm の命令で計算するので、他の import は module を大きくし、V8 の Instance を重くするだけ。
//!   最適化の段が `Import::Load`・`Import::Store` の他を呼ばないことは jit-tier が確かめる。
//! - 最適化の段は、一度だけ使う値と定数を局所変数に置かず、使う所で式のまま書く (`inlined`)。
//! - 頁の世代の対応と保護は、頁が一つの実体の区間に見えていれば頁ごとの識別 (`MapId::Page`) にする。
//!   アドレス空間の世代にすると、ヒープの確保のたびに全てのブロックを訳し直す (headless で訳した
//!   ブロックの 8 割を捨てていた)。

use crate::{Repo, Report, Rule};

const WASM: &str = "crates/sake-wasm/src/";
const BODY: &str = "crates/sake-wasm/src/body.rs";
const SIMPLIFY: &str = "crates/sake-ssa/src/simplify.rs";
const TIER: &str = "crates/sake-wasm/src/tier.rs";
const EMIT: &str = "crates/sake-wasm/src/emit.rs";
const DISPATCH: &str = "crates/sake-wasm/src/dispatch.rs";
const STAGES: &str = "crates/sake-wasm/src/dispatch/stages.rs";
/// 守る約束 (行の断片) と、外したときに起きること。
const MEM: &str = "crates/sake/src/mem.rs";
const KEEPS: [(&str, &str, &str); 5] = [
    (MEM, "let map = self.page_mapping(page).unwrap_or(MapId::Space(space.get()));", "頁の世代がアドレス空間の世代で、どこかの対応が変わるたびに全てのブロックを訳し直す"),
    (DISPATCH, "Tiering::Direct => match lift(bus, eip, gate, &heads.optimized, meter) {", "最適化の段のブロックが全ての演算を import する"),
    (TIER, "    let inline = inlined(block, &main);\n", "最適化の段が一度だけ使う値も局所変数に置く"),
    (TIER, "    tier.op(Instruction::I64LtU);\n    tier.short_if();\n", "最適化の段が周の初めに実行量を確かめない"),
    (STAGES, "    let deduped = sake_ssa::dedupe::dedupe_loads_changed(&simple);\n    meter.leave(open);\n    // 除いた読み出しが無ければ、簡約し直さず、無変更のブロックも複製しない。\n    let lifted = match deduped {\n        Some(deduped) => {\n            let open = meter.enter(Frame::Phase(Phase::Simplify));\n            let again = sake_ssa::simplify::simplify(&deduped);\n            meter.leave(open);\n            again\n        }\n        None => simple,\n    };\n", "無変更のブロックを複製するか、読み出しを除かなかったブロックも簡約し直す"),
];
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
    for path in [EMIT, TIER] {
        for (at, line) in repo.text(path).lines().enumerate() {
            if SECTIONS.iter().any(|section| line.contains(section)) {
                report.add(path, at.saturating_add(1), "ブロックごとに module の頭の section を組み立てている。翻訳器が一度だけ作る Head を使う");
            }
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

/// 自己試験: ブロックごとに module の頭を組み立てる。
fn head_per_block(repo: &mut Repo) {
    repo.edit(EMIT, |text| text.replacen("    let code = body.bytes();\n", "    let code = body.bytes();\n    let _types = TypeSection::new();\n", 1));
}

/// 自己試験: 読み出しを除かなくても簡約し直す。
fn simplify_twice(repo: &mut Repo) {
    repo.edit(STAGES, |text| text.replacen("        None => simple,", "        None => sake_ssa::simplify::simplify(&simple),", 1));
}

/// 自己試験: 無変更のブロックも重複ロードの削減で複製する。
fn clone_unchanged(repo: &mut Repo) {
    repo.edit(STAGES, |text| text.replacen("let deduped = sake_ssa::dedupe::dedupe_loads_changed(&simple);", "let deduped = Some(sake_ssa::dedupe::dedupe_loads(&simple));", 1));
}

/// 自己試験: 最適化の段のブロックが全ての import を持つ頭で作られる。
fn tier_with_all_imports(repo: &mut Repo) {
    repo.edit(DISPATCH, |text| text.replacen("lift(bus, eip, gate, &heads.optimized, meter)", "lift(bus, eip, gate, &heads.baseline, meter)", 1));
}

/// 自己試験: 最適化の段が全ての値を局所変数に置く。
fn every_value_in_a_local(repo: &mut Repo) {
    repo.edit(TIER, |text| text.replacen("    let inline = inlined(block, &main);\n", "    let inline = vec![false; block.nodes.len()];\n", 1));
}

/// 自己試験: 頁の世代をアドレス空間の世代にする。
fn space_wide_generation(repo: &mut Repo) {
    repo.edit(MEM, |text| text.replacen("let map = self.page_mapping(page).unwrap_or(MapId::Space(space.get()));", "let map = MapId::Space(space.get());", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "translator-cost",
    about: "翻訳器は命令の値の列を作らず関数の本体へその場で符号にし、簡約の共有の表はハッシュ表を使う。最適化の段は周の初めに実行量を確かめる。module の頭は一度だけ作り、要らない二度目の簡約をしない。最適化の段はメモリの import だけを持ち、一度だけ使う値を式のまま書く。頁の世代は頁ごとの対応の識別",
    check: translator_cost,
    breaks: &[instruction_list, tree_table, budget_per_step, head_per_block, simplify_twice, tier_with_all_imports, every_value_in_a_local, space_wide_generation, clone_unchanged],
};
