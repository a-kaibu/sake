//! 規則 `links-kept-sealed`: 実行をまたいでつなぎを残すのは、前の実行の終わりに封じた印が保たれたときだけ。
//!
//! 統括の `run_metered` は、始まりに `self.chain.resume(bus, gate)` が偽なら (印が崩れた・封じていない) つなぎと
//! 見張りを外し (`self.unlink();`・`bus.unwatch();`)、成功した実行の終わり (`Ok(ran)` の直前) で印を封じる
//! (`self.chain.seal(bus, gate);`)。`Chain::resume` は、メモリ・境界・見張りの世代を比べ、対応の世代が変わったら
//! つないだブロックの頁の世代を数え直す。どれかが欠けると、ホストが API の間に書いた・対応を変えた命令や、
//! 境界の中へ、つないだ古いブロックから移る (試験は sake-wasm の differential keep)。

use crate::{Repo, Report, Rule};

/// 実行の統括。
const DISPATCH: &str = "crates/sake-wasm/src/dispatch.rs";
/// つないだブロックの覚え。
const CHAIN: &str = "crates/sake-wasm/src/dispatch/chain.rs";
/// 始まりの確かめ (偽ならつなぎと見張りを外す)。
const RESUME: [&str; 3] = ["        if !self.chain.resume(bus, gate) {", "            self.unlink();", "            bus.unwatch();"];
/// 終わりの封じ。
const SEAL: [&str; 2] = ["        self.chain.seal(bus, gate);", "        Ok(ran)"];
/// `Chain::resume` が比べるもの。
const COMPARED: [&str; 3] = ["(now.space, now.gate, now.epoch) != (sealed.space, sealed.gate, sealed.epoch)", "now.map == sealed.map", "bus.mapping(*page) == *map"];

/// 行の並び `wanted` が `lines` の中に続けて現れる最初の位置。
fn find_run(lines: &[&str], wanted: &[&str]) -> Option<usize> {
    lines.windows(wanted.len()).position(|window| window == wanted)
}

/// 統括の実行が封じた印でだけつなぎを残し、`Chain::resume` が印の全てを比べる。
fn links_kept_sealed(repo: &Repo, report: &mut Report) {
    let lines: Vec<&str> = repo.text(DISPATCH).lines().collect();
    let Some(start) = lines.iter().position(|line| line.contains("pub fn run_metered<")) else {
        report.add(DISPATCH, 1, "run_metered が無い (実行の入口の名前を変えたら、この規則も直す)");
        return;
    };
    let body = crate::miss_links::method_body(&lines, start);
    match find_run(body, &RESUME) {
        None => report.add(DISPATCH, start.saturating_add(1), "run_metered の始まりが、封じた印が保たれないとき (`!self.chain.resume(bus, gate)`) につなぎと見張りを外していない"),
        Some(at) => {
            let unconditional = body.get(..at).unwrap_or_default().iter().any(|line| line.trim() == "self.unlink();" || line.trim() == "bus.unwatch();");
            if unconditional {
                report.add(DISPATCH, start.saturating_add(1), "run_metered が印を確かめる前につなぎか見張りを外している (API から戻るたびにつなぎ直す)");
            }
        }
    }
    if find_run(body, &SEAL).is_none() {
        report.add(DISPATCH, start.saturating_add(1), "run_metered が成功した実行の終わり (`Ok(ran)` の直前) で印を封じていない (つなぎが実行をまたいで残らない)");
    }
    let seals = lines.iter().filter(|line| line.contains("self.chain.seal(")).count();
    if seals != 1 {
        report.add(DISPATCH, 1, format!("印を封じる所が {seals} か所 (run_metered の終わりの一か所だけ)"));
    }
    let chain = repo.text(CHAIN);
    for compared in COMPARED {
        if !chain.contains(compared) {
            report.add(CHAIN, 1, format!("Chain::resume が `{compared}` を確かめていない (崩れた印でつなぎを残す)"));
        }
    }
}

/// 規則 links-kept-sealed と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "links-kept-sealed",
    kind: crate::Kind::Structure,
    about: "統括は前の実行の終わりに封じた印が保たれたときだけつなぎを実行をまたいで残し、Chain::resume はメモリ・境界・見張りの世代・対応の世代を確かめる",
    check: links_kept_sealed,
    breaks: &[
        // 印を確かめずにいつも残す。
        |repo| repo.edit(DISPATCH, |text| text.replacen(RESUME[0], "        if false {", 1)),
        // 前のように、いつも外す。
        |repo| repo.edit(DISPATCH, |text| text.replacen(RESUME[0], "        self.unlink();\n        bus.unwatch();\n        if !self.chain.resume(bus, gate) {", 1)),
        // 封じない。
        |repo| repo.edit(DISPATCH, |text| text.replacen(SEAL[0], "", 1)),
        // 見張りの世代を比べない。
        |repo| repo.edit(CHAIN, |text| text.replacen(COMPARED[0], "(now.space, now.gate) != (sealed.space, sealed.gate)", 1)),
        // 対応が変わってもつないだブロックの頁の対応を確かめない。
        |repo| repo.edit(CHAIN, |text| text.replacen(COMPARED[2], "true", 1)),
    ],
};
