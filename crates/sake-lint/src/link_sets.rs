//! 規則 `link-sets`: つなぎの表は二つの欄の組で引き、組を取り合うブロックの入れ替えは統括の `Chain::claim` だけが決める。
//!
//! 一つの欄に一つのブロックだけだと、同じ欄に落ちる二つの熱いブロックが行き来するたびに相手を追い出し、どの移りも
//! ホストへ返る (体験版 e155 でホストからの呼び出し 156,101 回のうち 107,066 回がこれだった)。三つ以上が一つの組を取り
//! 合うときに毎回入れ替えると組の全てのブロックがホストへ返り、一度も入れ替えないともう走らないブロックが欄を持ち続ける
//! (Ekuma のインラインキャッシュが多くの形を見た所でも 64 回に一度だけ入れ替えるのと同じ決まり)。ここは
//!
//! - つなぎの module (`crates/sake-wasm/src/chain.rs`) が、EIP の欄の印が違えば相方の欄 (`I32Xor`) の印を見ること、
//! - 統括の `link` が欄を `self.chain.claim(start)` で求め、自分で欄の式を使わないこと、
//! - `Chain::claim` が取り合われた組で `RETRY` 回に一度だけ入れ替えること、
//! - 欄の式 `link_slot(` を、sake-wasm の欄を決める所 (abi・つなぎの module・`Chain`) と試験の外で使わないこと
//!   (実行器が自分で欄を決めると、統括が覚えた欄の持ち主と表が食い違う。型 `Slot` は統括だけが作る)
//!
//! を確かめる (振る舞いは sake-wasm の differential link の試験)。

use crate::{Repo, Report, Rule};

const CHAIN_MODULE: &str = "crates/sake-wasm/src/chain.rs";
const DISPATCH: &str = "crates/sake-wasm/src/dispatch.rs";
const CHAIN: &str = "crates/sake-wasm/src/dispatch/chain.rs";
/// 欄の式を使ってよいファイル。
const SLOT_HOMES: [&str; 3] = ["crates/sake-wasm/src/abi.rs", CHAIN_MODULE, CHAIN];
/// つなぎの module が相方の欄を引く並び。
const PARTNER: [&str; 3] = ["    body.instruction(&Instruction::LocalGet(SLOT));", "    body.instruction(&Instruction::I32Const(1));", "    body.instruction(&Instruction::I32Xor);"];
/// 統括が欄を求める式。
const CLAIM: &str = "let Claim::Take(slot) = self.chain.claim(start) else";
/// 取り合われた組で入れ替えを断る条件。
const RETRY: &str = "if contention.waits < RETRY {";

fn link_sets(repo: &Repo, report: &mut Report) {
    let module: Vec<&str> = repo.text(CHAIN_MODULE).lines().collect();
    if !module.windows(PARTNER.len()).any(|window| window == PARTNER) {
        report.add(CHAIN_MODULE, 1, "つなぎの module が、EIP の欄の印が違うときに組の相方の欄 (link_partner と同じ `slot ^ 1`) の印を見ない (同じ欄の二つのブロックが行き来するたびにホストへ返る)");
    }
    if !repo.text(DISPATCH).contains(CLAIM) {
        report.add(DISPATCH, 1, "統括の link が欄を `self.chain.claim(start)` で求めない (組の空きと取り合いの決まりを通さずに欄を決めている)");
    }
    if !repo.text(CHAIN).contains(RETRY) {
        report.add(CHAIN, 1, "Chain::claim が取り合われた組で RETRY 回に一度だけ入れ替える条件を持たない (毎回入れ替えると組の全てのブロックがホストへ返り、一度も入れ替えないと走らないブロックが欄を持ち続ける)");
    }
    for (path, text) in repo.under("crates/", ".rs") {
        if SLOT_HOMES.contains(&path) || path.contains("/tests/") || path.starts_with("crates/sake-lint/") {
            continue;
        }
        for (index, line) in text.lines().enumerate() {
            if line.contains("link_slot(") && !line.trim_start().starts_with("//") {
                report.add(path, index.saturating_add(1), "欄の式 link_slot を使う (欄は統括の Chain::claim だけが決め、実行器は渡された Slot に置く)");
            }
        }
    }
}

/// 規則 link-sets と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "link-sets",
    kind: crate::Kind::Structure,
    about: "つなぎの表は二つの欄の組で引き、組の空きと取り合いの入れ替えは統括の Chain::claim だけが決め (取り合われた組は RETRY 回に一度だけ入れ替える)、実行器は渡された欄に置く",
    check: link_sets,
    breaks: &[
        // 相方の欄を見ない (一つの欄に一つのブロック)。
        |repo| repo.edit(CHAIN_MODULE, |text| text.replacen(PARTNER[2], "    body.instruction(&Instruction::I32Or);", 1)),
        // 統括が自分で欄を決める。
        |repo| repo.edit(DISPATCH, |text| text.replacen(CLAIM, "let Claim::Take(slot) = Claim::Take(crate::abi::Slot::new(crate::abi::link_slot(start))) else", 1)),
        // 取り合われた組を毎回入れ替える。
        |repo| repo.edit(CHAIN, |text| text.replacen(RETRY, "if false {", 1)),
        // 実行器が自分で欄を決める。
        |repo| repo.edit("crates/sake-wasmi/src/lib.rs", |text| text.replacen("let slot = slot.index();", "let slot = abi::link_slot(start);", 1)),
    ],
};
