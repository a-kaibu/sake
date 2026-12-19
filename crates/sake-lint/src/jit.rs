//! 訳したコードの影 (レジスタとフラグの、命令の終わりに書き戻す局所変数) の約束。
//!
//! 影は最初に触れた所で命令の前の値に初期化される。Wasm の `if` の中で初めて作ると、条件が
//! 成り立たなかった道では初期化されず、書き戻しで 0 を書いてしまう (CMOV・BSF・CMPXCHG で
//! 実際に起きた誤り)。条件の中でレジスタやフラグを書くのは、同じ関数で条件の前に影を作った
//! とき (`shadow_reg`・`shadow_flags`) だけにする。
//!
//! 書き込みは、実行中のブロックの命令を書き換えたかを覚える `block_transfer` だけを通す。
//! Wasm の実行器 (`Engine` の実装) は `store` の結果を `Stored::of` で作る。どちらかを外すと、
//! 自分を書き換えたブロックが古い命令のまま走り続ける。

use crate::{Repo, Report};

/// 訳す側のコード。
pub(crate) const EMIT: &str = "crates/sake-wasm/src/";
/// 書き込みの道。
const TRANSFER: &str = "fn block_transfer(";
/// 影を作りうる書き込み。
const WRITES: [&str; 5] = [".set_part(", ".set_reg(", ".apply(", ".apply_const(", ".shadow_flags("];
/// 条件の前に影を作る呼び出し。
const SHADOWS: [&str; 2] = [".shadow_reg(", ".shadow_flags("];

pub(crate) fn starts_fn(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("fn ") || trimmed.starts_with("pub fn ") || trimmed.starts_with("pub(super) fn ") || trimmed.starts_with("pub(crate) fn ")
}

/// Wasm の `if` の中で、前に作っていない影へ書かない。
pub fn jit_shadow(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under(EMIT, ".rs") {
        let mut depth = 0usize;
        let mut shadowed = false;
        for (at, line) in text.lines().enumerate() {
            if starts_fn(line) {
                depth = 0;
                shadowed = false;
            }
            if depth == 0 && SHADOWS.iter().any(|call| line.contains(call)) {
                shadowed = true;
            }
            if depth > 0 && !shadowed && WRITES.iter().any(|call| line.contains(call)) {
                report.add(path, at.saturating_add(1), "Wasm の if の中で影を初めて作っている。条件の前に shadow_reg / shadow_flags で作るか、set_part_when を使う");
            }
            if line.contains(".open_if()") {
                depth = depth.saturating_add(1);
            }
            if line.contains(".close()") {
                depth = depth.saturating_sub(1);
            }
        }
    }
}

/// 書き込みは `block_transfer` だけを通し、実行器は `store` の結果を `Stored::of` で作る。
pub fn jit_store(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under(EMIT, ".rs") {
        // abi は約束、head は import の宣言、helpers と adapter はホストの側 (import を受ける) で、生成した
        // コードではない。
        if path.ends_with("/abi.rs") || path.ends_with("/head.rs") || path.ends_with("/helpers.rs") || path.ends_with("/adapter.rs") {
            continue;
        }
        let mut inside = false;
        for (at, line) in text.lines().enumerate() {
            if starts_fn(line) {
                inside = line.contains(TRANSFER);
            }
            if line.contains("Import::Store") && !inside && !line.contains("block_transfer(Import::Store") {
                report.add(path, at.saturating_add(1), "Import::Store を block_transfer の外で呼んでいる (書き換えの検出を通らない)");
            }
        }
    }
    for (path, text) in repo.under("crates/", ".rs") {
        let implements = text.lines().any(|line| line.trim_start().starts_with("impl") && line.contains(" Engine for "));
        // 別の実行器の `call` へそのまま渡す包み (試験の、失敗する実行器) は、その実行器の結果を使う。
        let delegates = text.contains("self.0.call(module, cpu, bus, run, code, chain)");
        if implements && !text.contains("Stored::of(") && !delegates {
            report.add(path, 1, "Engine を実装しているのに store の結果を Stored::of で作っていない");
        }
    }
}

/// 自己試験: `store` が `block_transfer` を通らなくなる。
pub(crate) fn direct_store(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/emit.rs", |text| {
        text.replace("        self.block_transfer(Import::Store, addr, width.bytes(), eip);", "        self.get(addr);\n        self.konst(width.bytes());\n        self.call(Import::Store);\n        self.exit_if(Code::Fault, eip);")
    });
}

/// 自己試験: wasmi の実行器が `store` の結果を自分で作る。
pub(crate) fn own_status(repo: &mut Repo) {
    repo.edit("crates/sake-wasmi/src/lib.rs", |text| text.replace("Stored::of(&written, access.addr, access.len, running, bus).number()", "i32::from(written.is_err())"));
}

/// 自己試験: `set_part_when` が条件の前に影を作らなくなる。
pub(crate) fn unshadowed(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/emit.rs", |text| text.replace("        self.shadow_reg(at.reg);\n        self.get(when);", "        self.get(when);"));
}

/// 最適化の段のコード。
pub(crate) const TIER: &str = "crates/sake-wasm/src/tier.rs";
/// 最適化の段の下の module (tier/*.rs)。
pub(crate) const TIER_DIR: &str = "crates/sake-wasm/src/tier/";

/// 最適化の段は演算の import を呼ばない (演算は Guest SSA の式をその場で計算する)。呼ぶ import は
/// メモリの読み書き (`Import::Load`・`Import::Store`) だけ。
pub fn jit_tier(repo: &Repo, report: &mut Report) {
    // tier.rs と、その下の module (tier/*.rs)。
    let files: Vec<(&str, &str)> = core::iter::once((TIER, repo.text(TIER))).chain(repo.under(TIER_DIR, ".rs")).collect();
    for (path, text) in &files {
        for (at, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            for (start, _) in line.match_indices("Import::") {
                let name: String = line.get(start.saturating_add(8)..).unwrap_or("").chars().take_while(char::is_ascii_alphanumeric).collect();
                if name != "Load" && name != "Store" {
                    report.add(path, at.saturating_add(1), format!("最適化の段が演算の import (Import::{name}) を使っている"));
                }
            }
        }
    }
    if !repo.has(TIER) {
        report.add(TIER, 1, "最適化の段が無い");
    }
    // 書き戻しの削減は、繰り返しが入口の値のまま残す欄 (kept) にだけ効く。値が入口の値に見えても、
    // 繰り返しが変える欄を書かずに抜けると、記憶には最初の周の値が残る。
    let text: String = files.iter().map(|(_, text)| *text).collect();
    // statepoint で書く所 (store_slot) と、入口で読むレジスタを決める所 (entry_reads) の二つ。
    if text.matches("if !(self.kept(index) && self.entry_value(index, value)) {").count() != 2 {
        report.add(TIER, 1, "statepoint で抜けるとき、繰り返しが残す欄 (kept) でない欄を書き戻さないことがある");
    }
    if text.matches("if !self.kept(index) {").count() != 2 {
        report.add(TIER, 1, "周の入口で抜けるときと次の周へ移るとき、繰り返しが残す欄 (kept) だけを飛ばしていない");
    }
}

/// 入口の値に見える値を、繰り返しが変える欄でも書き戻さない。
/// 最適化の段の規則の自己試験の壊し方。
pub(crate) const TIER_BREAKS: [fn(&mut Repo); 3] = [
    tier_calls_helper,
    |repo| {
        let tier = repo.text(TIER).to_owned();
        repo.remove(TIER);
        repo.edit("crates/sake-wasm/src/tier/mod.rs", |_| tier);
    },
    unkept_writeback,
];

/// 自己試験: 最適化の段が演算の import を呼ぶ。
fn tier_calls_helper(repo: &mut Repo) {
    repo.append(TIER, "fn add(t: &mut Tier<'_>) { t.op(Instruction::Call(abi::Import::Add.index())); }");
}

pub(crate) fn unkept_writeback(repo: &mut Repo) {
    repo.edit(TIER, |text| text.replace(&["if !(self.kept(index) && self.entry_", "value(index, value)) {"].concat(), "if !self.entry_value(index, value) {"));
}

/// 自己試験: 見えた出力だけを比べる。
pub(crate) fn compared_little(repo: &mut Repo) {
    repo.edit(TRANSLATED_RS, |text| {
        text.replace(
            &["(outcome, host.se", "en())"].concat(),
            "{
        let mut seen = host.seen();
        seen.files.clear();
        seen.directories.clear();
        seen.open.clear();
        seen.outputs.clear();
        seen.rings.clear();
        seen.inputs.clear();
        seen.waiting = 0;
        seen.submitted = 0;
        seen.cancels = 0;
        seen.ran = 0;
        (outcome, seen)
    }",
        )
    });
}

/// 翻訳の置き場。
pub(crate) const DISPATCH: &str = "crates/sake-wasm/src/dispatch.rs";
/// 置き場から項目を外す (または置き換える) 操作。
const DROPS: [&str; 3] = ["self.blocks.remove(", "self.blocks.insert(", "take(&mut self.blocks)"];
/// 置き場が守る約束 (行の断片) と、外したときに起きる誤り。
const KEEPS: [(&str, &str, &str); 6] = [
    (DISPATCH, "self.space != Some(bus.space())", "違うメモリを渡されても前のメモリで翻訳したコードを使う (Backing::space を比べる)"),
    (DISPATCH, "entry.gate == gate", "境界 (Gate) が変わっても前の境界で翻訳したコードを使う"),
    (DISPATCH, "if stamp.is_some() && entry.checked == stamp {", "印を持たないメモリ (None 同士) で、頁の世代を確かめずに前のコードを使う"),
    (DISPATCH, "entry.checked = if current { stamp } else { None };", "書き換わったと分かったブロックの印を覚え、次から確かめずに使う"),
    ("crates/sake/src/run.rs", "executor.begin();", "新しい実行が前の実行の翻訳したコードを使う (起動で Executor::begin を呼ぶ)"),
    (crate::node::SAKE_MJS, "this.blocks[index] = undefined;", "返された module の Instance を JavaScript が持ち続ける (jit_release で参照を消す)"),
];

/// 置き場から外した module は必ず実行器へ返し、置き場はメモリ・境界・実行ごとに分かれる。
pub fn jit_cache(repo: &Repo, report: &mut Report) {
    let text = repo.text(DISPATCH);
    let lines: Vec<&str> = text.lines().collect();
    let mut start = 0usize;
    for (at, line) in lines.iter().enumerate() {
        if starts_fn(line) {
            start = at;
        }
        if DROPS.iter().any(|drop| line.contains(drop)) {
            // 関数の終わりは次の関数の始まり (無ければファイルの終わり)。
            let end = lines.iter().enumerate().skip(at.saturating_add(1)).find(|(_, line)| starts_fn(line)).map_or(lines.len(), |(end, _)| end);
            let released = lines.get(start..end).is_some_and(|body| body.iter().any(|line| line.contains("self.engine.release(")));
            if !released {
                report.add(DISPATCH, at.saturating_add(1), "置き場から外した module を self.engine.release で実行器へ返していない (実行器の保持量が増え続ける)");
            }
        }
    }
    report.keeps(repo, &KEEPS);
}

/// 自己試験: 置き場から外した module を返さない。
pub(crate) fn kept_module(repo: &mut Repo) {
    repo.edit(DISPATCH, |text| text.replacen("            self.engine.release(entry.module);\n        }\n    }", "        }\n    }", 1));
}

/// 自己試験: 境界を比べない。
pub(crate) fn ignored_gate(repo: &mut Repo) {
    repo.edit(DISPATCH, |text| text.replace(".filter(|entry| entry.gate == gate)", ""));
}

/// 自己試験: 印が分からないメモリでも、確かめずに前のコードを使う。
pub(crate) fn unknown_stamp_trusted(repo: &mut Repo) {
    repo.edit(DISPATCH, |text| text.replace("if stamp.is_some() && entry.checked == stamp {", "if entry.checked == stamp {"));
}

/// 自己試験: 違うメモリでも置き場を捨てない。
pub(crate) fn one_space(repo: &mut Repo) {
    repo.edit(DISPATCH, |text| text.replace(&["self.space != ", "Some(bus.space())"].concat(), "false"));
}

/// 自己試験: 実行の始まりで置き場を捨てない。
pub(crate) fn no_begin(repo: &mut Repo) {
    repo.edit("crates/sake/src/run.rs", |text| text.replace(&["executor", ".begin();"].concat(), ""));
}

/// 自己試験: JavaScript が返された Instance を持ち続ける。
pub(crate) fn kept_instance(repo: &mut Repo) {
    repo.edit(crate::node::SAKE_MJS, |text| text.replace(&["this.blocks[index]", " = undefined;"].concat(), ""));
}

/// 受け口の二語目 (`sake_jit_high`) を演算し直さない: 演算の口が覚えた値で答える。確保しないことは
/// 規則 hot-path (docs/hot-paths.toml) と数のゲート (sake-bench) が確かめる。
pub fn jit_hot_path(repo: &Repo, report: &mut Report) {
    let exports = crate::node::EXPORTS_RS;
    let text = repo.text(exports).replace("\r\n", "\n");
    if !text.contains("let [low, high] = adapter::answer(import, args);") || !text.contains("pub extern \"C\" fn sake_jit_high() -> i64 {\n    HIGH.with(Cell::get)\n}") {
        report.add(exports, 1, "jit_high を演算の口が覚えた二語目で答えていない (掛け算と割り算を演算し直す)");
    }
}

/// 翻訳した実行と参照実行器を比べる道具。
pub(crate) const TRANSLATED_RS: &str = "crates/sake/tests/common/translate.rs";
/// 翻訳した実行を比べる試験。
const TRANSLATED_TESTS: [&str; 2] = ["crates/sake/tests/translated.rs", "crates/sake/tests/translated_api.rs"];

/// 偽のホスト。
pub(crate) const FAKE_RS: &str = "crates/sake/src/host/fake.rs";

/// 翻訳した実行の比較は、ホストから見えた全て (`FakeHost::seen`) を比べる。`seen` は偽のホストの
/// 全ての欄を分けて読む (欄を足すと、扱うまでビルドが通らない)。
pub fn translated_sees_all(repo: &Repo, report: &mut Report) {
    if !repo.text(TRANSLATED_RS).replace("\r\n", "\n").contains("    (outcome, host.seen())\n") {
        report.add(TRANSLATED_RS, 1, "翻訳した実行の比較が、ホストから見えた全て (host.seen()) を比べていない");
    }
    for path in [TRANSLATED_RS].into_iter().chain(TRANSLATED_TESTS) {
        let text = repo.text(path);
        for part in ["host.stdout()", "host.submitted()", "host.frames()", "host.sounds()"] {
            if text.contains(part) {
                report.add(path, 1, format!("翻訳した実行の比較が {part} の一部だけを比べている (host.seen() を比べる)"));
            }
        }
    }
    let fake = repo.text(FAKE_RS).replace("\r\n", "\n");
    let Some(fields) = fake.split("pub struct FakeHost {\n").nth(1).and_then(|rest| rest.split("\n}\n").next()) else {
        report.add(FAKE_RS, 1, "偽のホスト (pub struct FakeHost) が無い");
        return;
    };
    let names: Vec<&str> = fields.lines().filter_map(|line| line.trim().split_once(':').map(|(name, _)| name)).filter(|name| !name.starts_with("//")).collect();
    let pattern = fake.lines().find(|line| line.trim_start().starts_with("let FakeHost {")).unwrap_or("");
    if pattern.contains("..") || names.iter().any(|name| !pattern.contains(&format!(" {name}")) ) {
        report.add(FAKE_RS, 1, "FakeHost::seen が偽のホストの全ての欄を分けて読んでいない (`..` を使わない)");
    }
}
