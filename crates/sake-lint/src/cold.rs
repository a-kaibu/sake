//! 冷たい入口: 翻訳する前に参照実行器で走らせる回数 (`TargetProfile::translate_after`) の約束。
//!
//! 参照実行器は翻訳と同じ区切り (制御を移す命令) で止まらないと、入口ではない所を入口として数え、
//! 翻訳したブロックの境目が変わる。置き場を空にしたのに回数を残すと、別のメモリの同じアドレスの
//! 回数を引き継ぐ。数えずに翻訳すると、数回しか走らないコードの翻訳と読み込みが戻る。
//!
//! 段上げ: 最初の命令を持ち上げない (Guest SSA が式にしない) ブロックは、その命令だけのブロックに
//! 作り直す。作り直さないと、続きの命令も baseline の演算の import を呼び続ける (compute で 149,253 回が
//! 40,681 回になった)。

use crate::{Repo, Report, Rule};

const DISPATCH: &str = "crates/sake-wasm/src/dispatch.rs";
const STAGES: &str = "crates/sake-wasm/src/dispatch/stages.rs";
const EMIT: &str = "crates/sake-wasm/src/emit.rs";

/// 守る約束 (行の断片) と、外したときに起きる誤り。
const KEEPS: [(&str, &str, &str); 7] = [
    (STAGES, "let ends = decoded.inst().is_ok_and(|inst| ends_block(inst.op));", "冷たい入口の実行が、翻訳と同じ区切りで止まらない"),
    (DISPATCH, "        self.cold.clear();\n    }", "置き場を空にしても、冷たい入口の回数が残る"),
    (DISPATCH, "                if self.cold(eip) {", "冷たい入口を数えずに翻訳する"),
    (EMIT, "tiering: Tiering::Direct, translate_after: COLD_RUNS };", "製品の翻訳の形が、冷たい入口を参照実行器で走らせないか、baseline を経て最適化の段へ上がる (翻訳と V8 の読み込みが二度になる)"),
    (DISPATCH, "Err(CompileError::Empty(_)) => (baseline(bus, eip, gate, TargetProfile { block_limit: BlockLimit::ONE, ..self.profile }, head, meter), Tier::Settled),", "初めから最適化の段で翻訳するとき、最初の命令を持ち上げないブロックの続きが baseline のまま走る"),
    (DISPATCH, "Tiering::Baseline | Tiering::Direct => return Ok(()),", "初めから最適化の段で訳したブロックや baseline だけのブロックを、走った回数で作り直す"),
    (DISPATCH, "Err(CompileError::Empty(_)) => return self.split_unlifted(bus, eip, gate, meter),", "最初の命令を持ち上げないブロックの続きが、最適化の段へ上がらず baseline のまま走る"),
];

/// 冷たい入口は数えてから翻訳し、翻訳と同じ区切りで参照実行器が走らせる。
pub fn cold_entries(repo: &Repo, report: &mut Report) {
    report.keeps(repo, &KEEPS);
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 7] = [no_boundary, kept_counts, eager, unsplit, through_baseline, direct_unsplit, recount_direct];

/// 自己試験: 一つの命令ごとに入口として数える。
fn no_boundary(repo: &mut Repo) {
    repo.edit(STAGES, |text| text.replace(&["is_ok_and(|inst| ends_", "block(inst.op))"].concat(), "is_ok()"));
}

/// 自己試験: 置き場を空にしても回数を残す。
fn kept_counts(repo: &mut Repo) {
    repo.edit(DISPATCH, |text| text.replace(&["        self.cold", ".clear();\n    }"].concat(), "    }"));
}

/// 自己試験: 製品の形で数えない。
fn eager(repo: &mut Repo) {
    repo.edit(EMIT, |text| text.replace(&["translate_after: COLD", "_RUNS };"].concat(), "translate_after: 0 };"));
}

/// 自己試験: 最初の命令を持ち上げないブロックを作り直さない。
fn unsplit(repo: &mut Repo) {
    repo.edit(DISPATCH, |text| text.replace(&["Err(CompileError::Empty(_)) => return self.split_", "unlifted(bus, eip, gate, meter),"].concat(), "Err(CompileError::Empty(_)) => return Ok(()),"));
}

/// 自己試験: 製品の形が baseline を経て最適化の段へ上がる。
fn through_baseline(repo: &mut Repo) {
    repo.edit(EMIT, |text| text.replace(&["tiering: Tiering::", "Direct, translate_after: COLD_RUNS };"].concat(), "tiering: Tiering::After(16), translate_after: COLD_RUNS };"));
}

/// 自己試験: 初めから最適化の段で翻訳するとき、持ち上げない命令で始まるブロックを一つの命令に区切らない。
fn direct_unsplit(repo: &mut Repo) {
    repo.edit(DISPATCH, |text| text.replace(&["Err(CompileError::Empty(_)) => (baseline(bus, eip, gate, TargetProfile { block_", "limit: BlockLimit::ONE, ..self.profile }, head, meter), Tier::Settled),"].concat(), "Err(CompileError::Empty(_)) => (baseline(bus, eip, gate, self.profile, head, meter), Tier::Settled),"));
}

/// 自己試験: 初めから最適化の段で訳したブロックも数えて作り直す。
fn recount_direct(repo: &mut Repo) {
    repo.edit(DISPATCH, |text| text.replace(&["Tiering::Baseline | Tiering::", "Direct => return Ok(()),"].concat(), "Tiering::Baseline => return Ok(()),
            Tiering::Direct => 16,"));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "cold-entries",
    kind: crate::Kind::Pin,
    about: "翻訳する前の冷たい入口は、数えてから翻訳し、翻訳と同じ区切りで参照実行器が走らせ、置き場と一緒に回数を捨てる。最初の命令を持ち上げないブロックは、その命令だけに作り直す。製品の形は baseline を経ずに最適化の段で翻訳する",
    check: cold_entries,
    breaks: &BREAKS,
};
