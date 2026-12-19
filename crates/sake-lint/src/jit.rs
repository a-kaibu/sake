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
}

/// 最適化の段の規則の自己試験の壊し方。
pub(crate) const TIER_BREAKS: [fn(&mut Repo); 2] = [tier_calls_helper, |repo| repo.remove(TIER)];

/// 自己試験: 最適化の段が演算の import を呼ぶ。
fn tier_calls_helper(repo: &mut Repo) {
    repo.append(TIER, "fn add(t: &mut Tier<'_>) { t.op(Instruction::Call(Import::Add.index())); }");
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
pub(crate) const FAKE_RS: &str = "crates/sake-host-fake/src/lib.rs";

/// 偽のホストを分けて読む形 (pattern) を集める。
struct FakeHostPatterns {
    /// `..` で欄を読み飛ばす形の行。
    rests: Vec<usize>,
    /// `seen` の中で全ての欄を分けて読む形があるか。
    whole_in_seen: bool,
    /// いま `seen` の中を読んでいるか。
    in_seen: bool,
}

impl<'ast> syn::visit::Visit<'ast> for FakeHostPatterns {
    fn visit_impl_item_fn(&mut self, item: &'ast syn::ImplItemFn) {
        let outer = self.in_seen;
        self.in_seen = item.sig.ident == "seen";
        syn::visit::visit_impl_item_fn(self, item);
        self.in_seen = outer;
    }

    fn visit_pat_struct(&mut self, pat: &'ast syn::PatStruct) {
        if pat.path.segments.last().is_some_and(|segment| segment.ident == "FakeHost") {
            match &pat.rest {
                Some(rest) => self.rests.push(rest.dot2_token.spans[0].start().line),
                None => self.whole_in_seen |= self.in_seen,
            }
        }
        syn::visit::visit_pat_struct(self, pat);
    }
}

/// 翻訳した実行の比較は、ホストから見えた全て (`FakeHost::seen`) を比べる。比べる道具 `execute` が
/// `(Outcome, Seen)` を返すので、一部だけを返す形は型が通さない。ここは、試験が一部の読み口
/// (`host.stdout()` など) で比べないことと、`seen` が偽のホストの全ての欄を形で分けて読み
/// (欄を足すと、扱うまでビルドが通らない)、`..` で読み飛ばす形がどこにも無いことを確かめる。
pub fn translated_sees_all(repo: &Repo, report: &mut Report) {
    for path in [TRANSLATED_RS].into_iter().chain(TRANSLATED_TESTS) {
        let text = repo.text(path);
        for part in ["host.stdout()", "host.submitted()", "host.frames()", "host.sounds()"] {
            if text.contains(part) {
                report.add(path, 1, format!("翻訳した実行の比較が {part} の一部だけを比べている (host.seen() を比べる)"));
            }
        }
    }
    let mut patterns = FakeHostPatterns { rests: Vec::new(), whole_in_seen: false, in_seen: false };
    for (path, text) in repo.under("crates/sake-host-fake/src/", ".rs") {
        let Ok(file) = report.parsed(text) else {
            report.add(path, 1, "構文を読めない");
            continue;
        };
        let before = patterns.rests.len();
        syn::visit::Visit::visit_file(&mut patterns, &file);
        for line in patterns.rests.split_off(before) {
            report.add(path, line, "偽のホストを `..` で読み飛ばしている (欄を足したときにビルドが止まらない)");
        }
    }
    if !patterns.whole_in_seen {
        report.add(FAKE_RS, 1, "FakeHost::seen が偽のホストの全ての欄を形 (let FakeHost { .. } = self) で分けて読んでいない");
    }
}
