//! 規則 `cache-evicts-unused`: 置き場が上限に届いたら、使っていないブロックから追い出す (レビュー 4db864a F05)。
//!
//! 上限に届くたびに置き場を全て捨てると、大きなゲームでは毎フレーム走る描画や CRT のブロックまで捨てて
//! 訳し直す。空きを作る `make_room` は時計の順 (`evict_one`) で使っていないブロックを選び、全てを捨てる
//! `forget` (メモリが替わったときだけのもの) を呼ばない。ここは `make_room` の本体を調べる。

use crate::{Repo, Report, Rule};

/// 実行の統括。
const DISPATCH: &str = "crates/sake-wasm/src/dispatch.rs";

/// 空きを作る関数は、使っていないブロックを選んで追い出し、全てを捨てない。
fn cache_evicts_unused(repo: &Repo, report: &mut Report) {
    let lines: Vec<&str> = repo.text(DISPATCH).lines().collect();
    let Some(start) = lines.iter().position(|line| line.contains("fn make_room<")) else {
        report.add(DISPATCH, 1, "fn make_room が無い (空きを作る関数の名前を変えたら、この規則も直す)");
        return;
    };
    let body = crate::miss_links::method_body(&lines, start);
    let line_of = |at: usize| start.saturating_add(at).saturating_add(1);
    if let Some(at) = body.iter().position(|line| line.split("//").next().unwrap_or("").contains("self.forget")) {
        report.add(DISPATCH, line_of(at), "make_room が置き場を全て捨てる (使っていないブロックから self.evict_one() で選んで追い出す)");
    }
    if !body.iter().any(|line| line.contains("self.evict_one()")) {
        report.add(DISPATCH, line_of(0), "make_room が self.evict_one() で追い出すブロックを選んでいない");
    }
}

/// 規則 cache-evicts-unused と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "cache-evicts-unused",
    kind: crate::Kind::Structure,
    about: "置き場が上限に届いたら、時計の順 (evict_one) で使っていないブロックから追い出し、置き場を全て捨てない",
    check: cache_evicts_unused,
    breaks: &[
        |repo| repo.edit(DISPATCH, |text| text.replacen("        self.unlink();\n        while full(", "        self.forget::<B>();\n        while full(", 1)),
        |repo| repo.edit(DISPATCH, |text| text.replacen("while full(self.blocks.len(), self.engine.held()) && self.evict_one() {}", "while full(self.blocks.len(), self.engine.held()) && self.blocks.pop_first().is_some() {}", 1)),
    ],
};
