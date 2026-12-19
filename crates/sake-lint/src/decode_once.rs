//! 規則 `decode-once`: 参照実行器で走らせる段は、区切りを調べた解読をそのまま実行する (レビュー 4db864a F04)。
//!
//! 冷たい入口を参照実行器で走らせるとき、区切り (制御を移す命令か) を調べるために解読した命令を捨て、
//! `step` がもう一度最大 15 バイトを読んで解読していた。x86 の解読は可変長で重く、翻訳する価値の低い
//! コードほどこの道を通る。段 (dispatch/stages.rs) は `decode_at` で一度だけ解読し、`step_decoded` へ渡す。
//! ここは段の中の `fetch_decode(` と、解読を受け取らない `step(` の呼び出しを探す。

use crate::{Repo, Report, Rule};

/// 参照実行器で走らせる段。
const STAGES: &str = "crates/sake-wasm/src/dispatch/stages.rs";

/// 段は解読を一度だけ行い、解読した命令を実行する。
fn decode_once(repo: &Repo, report: &mut Report) {
    for (at, line) in repo.text(STAGES).lines().enumerate() {
        let code = line.split("//").next().unwrap_or("");
        let line_no = at.saturating_add(1);
        if code.contains("fetch_decode(") {
            report.add(STAGES, line_no, "fetch_decode で解読している (decode_at で解読し、その結果を step_decoded へ渡す)");
        }
        let bare_step = code.match_indices("step(").any(|(index, _)| !code[..index].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_'));
        if bare_step {
            report.add(STAGES, line_no, "step を呼んでいる (命令を読み直す。decode_at の解読を step_decoded へ渡す)");
        }
    }
}

/// 規則 decode-once と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "decode-once",
    kind: crate::Kind::Structure,
    about: "参照実行器で走らせる段は、区切りを調べた解読 (decode_at) をそのまま step_decoded で実行し、同じ命令を二度読んで解読しない",
    check: decode_once,
    breaks: &[
        |repo| repo.edit(STAGES, |text| text.replacen("let ends = decoded.inst().is_ok_and(", "let ends = sake_cpu::exec::fetch_decode(bus, cpu.eip).is_ok_and(", 1)),
        |repo| repo.edit(STAGES, |text| text.replacen("match step_decoded(cpu, bus, decoded) {", "match sake_cpu::exec::step(cpu, bus) {", 1)),
    ],
};
