//! 規則 `links-kept-sealed`: 実行をまたいでつなぎを残すのは、前の実行の終わりに封じた印が保たれたときだけ。
//!
//! ブロックの出し入れの `Shelf::resume` は、`self.chain.resume(bus, gate)` が偽なら (印が崩れた・封じていない) つなぎと
//! 見張りを外す (`self.unlink();`・`bus.unwatch();`)。二つの統括 (32 ビットと 64 ビット) の `run_metered` は、始まりに一度
//! `self.shelf.resume(bus, gate)` を呼び、成功した実行の終わり (`Ok(..)` の直前) で印を封じる
//! (`self.shelf.chain.seal(bus, gate);`)。`Chain::resume` は、メモリ・境界・見張りの世代を比べ、対応の世代が変わったら
//! つないだブロックの頁の世代を数え直す。どれかが欠けると、ホストが API の間に書いた・対応を変えた命令や、
//! 境界の中へ、つないだ古いブロックから移る (試験は sake-wasm の differential keep)。

use crate::{Repo, Report, Rule};

/// 実行の統括と、その始まり (32 ビットの統括は、別のメモリなら番地で覚えた x87 の形も忘れる)、その成功した終わり。
const DISPATCHERS: [(&str, &[&str], &str); 2] = [
    ("crates/sake-wasm/src/dispatch.rs", &["        if self.shelf.resume(bus, gate) {", "            self.shapes.clear();", "        }"], "        Ok(ran)"),
    ("crates/sake-wasm/src/wide/dispatch.rs", &["        self.shelf.resume(bus, gate);"], "        Ok(Ran { exit, steps })"),
];
/// ブロックの出し入れ。
const SHELF: &str = "crates/sake-wasm/src/shelf.rs";
/// つないだブロックの覚え。
const CHAIN: &str = "crates/sake-wasm/src/links.rs";
/// 始まりの確かめ (偽ならつなぎと見張りを外す)。
const RESUME: [&str; 3] = ["        if !self.chain.resume(bus, gate) {", "            self.unlink();", "            bus.unwatch();"];
/// 終わりの封じ。
const SEAL: &str = "        self.shelf.chain.seal(bus, gate);";
/// `Chain::resume` が比べるもの。
const COMPARED: [&str; 3] = ["(now.space, now.gate, now.epoch) != (sealed.space, sealed.gate, sealed.epoch)", "now.map == sealed.map", "bus.mapping(*page) == *map"];

/// 行の並び `wanted` が `lines` の中に続けて現れる最初の位置。
fn find_run(lines: &[&str], wanted: &[&str]) -> Option<usize> {
    lines.windows(wanted.len()).position(|window| window == wanted)
}

/// 統括の実行が封じた印でだけつなぎを残し、`Chain::resume` が印の全てを比べる。
fn links_kept_sealed(repo: &Repo, report: &mut Report) {
    let lines: Vec<&str> = repo.text(SHELF).lines().collect();
    if let Some((start, body)) = crate::miss_links::find_method(&lines, SHELF, "pub(crate) fn resume<", "実行の始まり", report) {
        match find_run(body, &RESUME) {
            None => report.add(SHELF, start.saturating_add(1), "Shelf::resume が、封じた印が保たれないとき (`!self.chain.resume(bus, gate)`) につなぎと見張りを外していない"),
            Some(at) => {
                let unconditional = body.get(..at).unwrap_or_default().iter().any(|line| line.trim() == "self.unlink();" || line.trim() == "bus.unwatch();");
                if unconditional {
                    report.add(SHELF, start.saturating_add(1), "Shelf::resume が印を確かめる前につなぎか見張りを外している (API から戻るたびにつなぎ直す)");
                }
            }
        }
    }
    for (path, begin, done) in DISPATCHERS {
        let lines: Vec<&str> = repo.text(path).lines().collect();
        let Some((start, body)) = crate::miss_links::find_method(&lines, path, "pub fn run_metered<", "実行の入口", report) else { continue };
        if find_run(body, begin).is_none() {
            report.add(path, start.saturating_add(1), format!("run_metered の始まりが `{}` でない (前の実行のつなぎか、別のメモリの番地で覚えたことを確かめずに使う)", begin.join("\n").trim()));
        }
        if find_run(body, &[SEAL, done]).is_none() {
            report.add(path, start.saturating_add(1), format!("run_metered が成功した実行の終わり (`{}` の直前) で印を封じていない (つなぎが実行をまたいで残らない)", done.trim()));
        }
        let seals = lines.iter().filter(|line| line.contains(".seal(")).count();
        if seals != 1 {
            report.add(path, 1, format!("印を封じる所が {seals} か所 (run_metered の終わりの一か所だけ)"));
        }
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
        |repo| repo.edit(SHELF, |text| text.replacen(RESUME[0], "        if false {", 1)),
        // 前のように、いつも外す。
        |repo| repo.edit(SHELF, |text| text.replacen(RESUME[0], "        self.unlink();\n        bus.unwatch();\n        if !self.chain.resume(bus, gate) {", 1)),
        // 封じない。
        |repo| repo.edit(DISPATCHERS[0].0, |text| text.replacen(SEAL, "", 1)),
        |repo| repo.edit(DISPATCHERS[1].0, |text| text.replacen(SEAL, "", 1)),
        // 始まりに確かめない。
        |repo| repo.edit(DISPATCHERS[1].0, |text| text.replacen("        self.shelf.resume(bus, gate);", "", 1)),
        // 別のメモリへ移っても、番地で覚えた x87 の形を忘れない。
        |repo| repo.edit(DISPATCHERS[0].0, |text| text.replacen("        if self.shelf.resume(bus, gate) {\n            self.shapes.clear();\n        }", "        self.shelf.resume(bus, gate);", 1)),
        // 見張りの世代を比べない。
        |repo| repo.edit(CHAIN, |text| text.replacen(COMPARED[0], "(now.space, now.gate) != (sealed.space, sealed.gate)", 1)),
        // 対応が変わってもつないだブロックの頁の対応を確かめない。
        |repo| repo.edit(CHAIN, |text| text.replacen(COMPARED[2], "true", 1)),
    ],
};
