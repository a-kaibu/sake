//! Node のホストの約束: Rust (crates/sake-node) と JavaScript (node/sake.mjs) の間の関数の名前と、
//! 状態の記憶の位置が一致すること。違えば、読み込みの時か、ブロックを呼んだ時に初めて壊れる。

use crate::{Repo, Report};

/// JavaScript が与える関数の宣言。
pub(crate) const IMPORTS_RS: &str = "crates/sake-node/src/imports.rs";
/// JavaScript から呼ぶ関数。
pub(crate) const EXPORTS_RS: &str = "crates/sake-node/src/exports.rs";
/// 受け渡しの領域の大きさ。
const ENGINE_RS: &str = "crates/sake-node/src/engine.rs";
/// 状態の記憶の位置。
const ABI_RS: &str = "crates/sake-wasm/src/abi.rs";
/// 受け口の module (ブロックの import を sake_node.wasm の export に繋ぐ)。
const ADAPTER_RS: &str = "crates/sake-wasm/src/adapter.rs";
/// JavaScript のホスト。
pub(crate) const SAKE_MJS: &str = "node/sake.mjs";
/// 記憶域の失敗の番号 (`StorageError::code`)。
const HOST_RS: &str = "crates/sake/src/host/mod.rs";

/// `StorageError::code` の腕 (`StorageError::名前 => 番号,`) の、JavaScript の定数の名前 (大文字の蛇の形) と番号。
fn storage_codes(text: &str) -> Vec<(String, u64)> {
    let mut codes = Vec::new();
    for line in text.lines() {
        let Some((name, number)) = line.trim().strip_prefix("StorageError::").and_then(|rest| rest.split_once(" => ")) else { continue };
        let Ok(number) = number.trim_end_matches(',').parse::<u64>() else { continue };
        let mut constant = String::new();
        for (at, c) in name.chars().enumerate() {
            if c.is_ascii_uppercase() && at > 0 {
                constant.push('_');
            }
            constant.push(c.to_ascii_uppercase());
        }
        codes.push((constant, number));
    }
    codes
}

/// `text` の中の `prefix` に続く数。
fn number_after(text: &str, prefix: &str) -> Option<u64> {
    let rest = text.lines().find_map(|line| line.trim_start().strip_prefix(prefix))?;
    rest.trim_end_matches(';').trim().parse().ok()
}

/// `unsafe extern "C"` の区画で宣言した関数の名前。
fn imported(text: &str) -> Vec<(String, usize)> {
    let mut inside = false;
    let mut names = Vec::new();
    for (at, line) in text.lines().enumerate() {
        if line.starts_with("unsafe extern \"C\" {") {
            inside = true;
        } else if inside && line.starts_with('}') {
            inside = false;
        } else if let Some(name) = line.trim_start().strip_prefix("fn ").filter(|_| inside).and_then(|rest| rest.split('(').next()) {
            names.push((name.to_owned(), at.saturating_add(1)));
        }
    }
    names
}

/// JavaScript が呼ぶ `exports.sake_*` の名前。
fn called(text: &str) -> Vec<(String, usize)> {
    let mut names = Vec::new();
    for (at, line) in text.lines().enumerate() {
        for piece in line.split("exports.").skip(1) {
            let name: String = piece.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            if name.starts_with("sake_") {
                names.push((name, at.saturating_add(1)));
            }
        }
    }
    names
}

/// 受け口が import する関数の名前 (`HOST_IMPORTS` の (module, 名前) の名前の方)。
fn adapter_imports(text: &str) -> Vec<String> {
    let Some(start) = text.find("pub const HOST_IMPORTS") else { return Vec::new() };
    let rest = text.get(start..).unwrap_or("");
    let list = rest.split_once('=').map_or("", |(_, list)| list.split_once(';').map_or("", |(list, _)| list));
    list.split('"').skip(1).step_by(2).skip(1).step_by(2).map(str::to_owned).collect()
}

/// JavaScript が受け口へ sake_node.wasm の sake_jit_* の export を渡す書き方。
const JIT_EXPORTS: &str = "filter(([name]) => name.startsWith(\"sake_jit_\"))";

/// 演算の口の名前 (`jit_` と、abi.rs の `Import::name` が返すメモリのアクセスでない名前)。
fn arith_names(abi: &str) -> Vec<String> {
    let Some(start) = abi.find("pub const fn name(self)") else { return Vec::new() };
    let body = abi.get(start..).and_then(|rest| rest.split_once("\n    }\n")).map_or("", |(body, _)| body);
    body.lines()
        .filter_map(|line| line.trim().strip_prefix("Import::"))
        .filter_map(|rest| rest.split_once("=> \"").map(|(_, name)| name.trim_end_matches("\",").to_owned()))
        .filter(|name| name != "load" && name != "store")
        .map(|name| ["jit_", name.as_str()].concat())
        .collect()
}

/// Rust と JavaScript の関数の名前と、状態の記憶の位置が一致する。
pub fn node_contract(repo: &Repo, report: &mut Report) {
    let script = repo.text(SAKE_MJS);
    let imports = imported(repo.text(IMPORTS_RS));
    if imports.is_empty() {
        report.add(IMPORTS_RS, 1, "JavaScript が与える関数の宣言 (unsafe extern \"C\") が無い");
    }
    for (name, line) in &imports {
        if !script.contains(&format!("      {name}: (")) {
            report.add(IMPORTS_RS, *line, format!("{name} を {SAKE_MJS} の imports() が与えていない"));
        }
    }
    let exports = repo.text(EXPORTS_RS);
    for (name, line) in called(script) {
        if !exports.contains(&format!("pub extern \"C\" fn {name}(")) {
            report.add(SAKE_MJS, line, format!("{name} は {EXPORTS_RS} に無い"));
        }
    }
    let adapter = adapter_imports(repo.text(ADAPTER_RS));
    if adapter.is_empty() {
        report.add(ADAPTER_RS, 1, "受け口が import する関数の表 (HOST_IMPORTS) が無い");
    }
    // sake の module の import (jit_*) は、JavaScript が sake_node.wasm の sake_jit_* の export を名前の
    // まま渡す。env の import は JavaScript が書く。
    let passes_exports = script.contains(JIT_EXPORTS);
    if !passes_exports {
        report.add(SAKE_MJS, 1, format!("受け口の sake の import を sake_node.wasm の export から渡していない (`{JIT_EXPORTS}` が無い)"));
    }
    for name in adapter.iter().chain(&arith_names(repo.text(ABI_RS))) {
        let given = if name.starts_with("jit_") {
            exports.contains(&format!("pub extern \"C\" fn sake_{name}(")) || exports.contains(&format!("    sake_{name} => "))
        } else {
            script.contains(&format!("{name}: "))
        };
        if !given {
            report.add(ADAPTER_RS, 1, format!("受け口の import {name} を与えるものが無い ({SAKE_MJS} か {EXPORTS_RS})"));
        }
    }
    // JavaScript の記憶域の失敗の番号は、Rust の StorageError::code と同じ (違えば失敗を取り違える)。
    let codes = storage_codes(repo.text(HOST_RS));
    if codes.len() < 8 {
        report.add(HOST_RS, 1, "StorageError::code の腕 (`StorageError::名前 => 番号,`) が読めない");
    }
    for (constant, number) in codes {
        if number_after(script, &format!("const {constant} = ")) != Some(number) {
            report.add(SAKE_MJS, 1, format!("`const {constant} = {number};` が無い (StorageError::code と違う)"));
        }
    }
    let abi = repo.text(ABI_RS);
    let pairs = [
        ("const STATE_LEN = ", abi, "pub const STATE_LEN: usize = "),
        ("const SCRATCH = ", abi, "pub const SCRATCH: u32 = "),
        ("const RUNNING = ", abi, "pub const RUNNING: u32 = "),
        ("const LINK_SLOTS = ", abi, "pub const LINK_SLOTS: u32 = "),
        ("const LINK_TAGS = ", abi, "pub const LINK_TAGS: u32 = "),
        ("const SCRATCH_LEN = ", repo.text(ENGINE_RS), "pub const SCRATCH_LEN: usize = "),
        ("const SCRATCH_LEN = ", abi, "pub const SCRATCH_BYTES: u32 = "),
    ];
    for (js, rust_text, rust) in pairs {
        let (left, right) = (number_after(script, js), number_after(rust_text, rust));
        if left.is_none() || left != right {
            report.add(SAKE_MJS, 1, format!("`{js}` ({left:?}) が Rust の `{rust}` ({right:?}) と違う"));
        }
    }
}

/// 性能のゲートの基準。
pub(crate) const BENCH: &str = "docs/bench.json";
/// 性能のゲート。
pub(crate) const BENCH_MJS: &str = "node/bench.mjs";
/// 記憶の予算。
pub(crate) const BUDGET: &str = "docs/memory-budget.json";
/// 予算が上限を持つ内訳 (設計書の guest・JIT・画像・音声・記録と、sake の線形メモリ全体と、
/// Wasm の実行器が持つ module)。
const PARTS: [&str; 7] = ["guest", "jit", "runtime", "engine", "image", "audio", "trace"];
/// 他の内訳の中にある内訳 (合計に足さない)。
const WITHIN_RUNTIME: [&str; 5] = ["guest", "jit", "image", "audio", "trace"];

/// CI が性能のゲートを走らせ、記憶の予算が全ての内訳に上限を持ち、基準が測った値を持つ。
pub fn bench_gate(repo: &Repo, report: &mut Report) {
    let ci = repo.text(crate::rules::CI).replace("\r\n", "\n");
    if !ci.contains("        run: scripts/ci/bench.sh\n") {
        report.add(crate::rules::CI, 1, "CI が性能のゲート (scripts/ci/bench.sh) を走らせていない");
    }
    let budget = repo.text(BUDGET);
    for part in PARTS {
        let positive = budget.lines().any(|line| {
            line.trim_start().starts_with(&format!("\"{part}\": {{ \"max_bytes\": ")) && !line.contains("\"max_bytes\": 0 ")
        });
        if !positive {
            report.add(BUDGET, 1, format!("記憶の予算に {part} の正の上限 (max_bytes) が無い"));
        }
    }
    for part in WITHIN_RUNTIME {
        if !budget.lines().any(|line| line.trim_start().starts_with(&format!("\"{part}\": {{")) && line.contains("\"within\": \"runtime\"")) {
            report.add(BUDGET, 1, format!("記憶の予算の {part} は sake の線形メモリの中にあるのに within が無い (合計で二度数える)"));
        }
    }
    if !repo.text(BENCH).contains("\"speedups\": [") || !repo.text(crate::node::BENCH_MJS).contains("bench.speedups") {
        report.add(BENCH, 1, "性能のゲートに、同じ機械で測った実行時間の比 (speedups) が無い");
    }
    if !budget.contains("\"total_max_bytes\": ") {
        report.add(BUDGET, 1, "記憶の予算に全体の上限 (total_max_bytes) が無い");
    }
    let bench = repo.text(BENCH);
    if bench.contains("\"baseline\": {}") || !bench.contains("\"helper_calls\": ") {
        report.add(BENCH, 1, "性能のゲートの基準に測った値が無い (node node/bench.mjs --update)");
    }
    // 時間を記録した機械の時間と比べると、CI のランナーごとの揺れ (1.5 倍以上) で落ちる。時間は同じ実行の中の比だけ。
    for (path, text) in [(BENCH, bench), (crate::node::BENCH_MJS, repo.text(crate::node::BENCH_MJS))] {
        for (at, line) in text.lines().enumerate() {
            if ["time_ratio", "time_slack", "baseline[key] *"].iter().any(|word| line.contains(word)) {
                report.add(path, at.saturating_add(1), "時間を基準 (記録した機械の時間) と比べている。時間は同じ実行の中の比 (speedups) だけで確かめる");
            }
        }
    }
    if !repo.text(BENCH_SH).contains("target/release/sake-bench") {
        report.add(BENCH_SH, 1, "CI の性能のゲートが数のゲートと性能契約 (sake-bench) を走らせていない");
    }
}

/// CI の性能のゲートのスクリプト。
const BENCH_SH: &str = "scripts/ci/bench.sh";

/// 自己試験: 実行時間を基準の時間と比べる。
pub(crate) fn absolute_time_gate(repo: &mut Repo) {
    repo.edit(crate::node::BENCH_MJS, |text| text.replacen("const failures = [];\n", "const failures = [];\nconst late = (key, values, baseline) => values[key] > baseline[key] * 1.75;\n", 1));
}

/// 自己試験: CI の性能のゲートが sake-bench を走らせない。
pub(crate) fn no_counts_gate(repo: &mut Repo) {
    repo.edit(BENCH_SH, |text| text.replace("target/release/sake-bench", "true"));
}

/// 自己試験: CI が性能のゲートを走らせなくなる。
pub(crate) fn no_bench_job(repo: &mut Repo) {
    repo.edit(crate::rules::CI, |text| text.replace("        run: scripts/ci/bench.sh\n", "        run: true\n"));
}

/// 自己試験: 音声の予算が消える。
pub(crate) fn no_audio_budget(repo: &mut Repo) {
    repo.edit(BUDGET, |text| text.replace("    \"audio\": { \"max_bytes\": 8388608, \"within\": \"runtime\" },\n", ""));
}

/// 自己試験: JavaScript が関数を一つ与えなくなる。
pub(crate) fn missing_import(repo: &mut Repo) {
    repo.edit(SAKE_MJS, |text| text.replace("      host_now: (", "      host_clock: ("));
}

/// 自己試験: JavaScript が受け口の import を一つ与えなくなる。
pub(crate) fn missing_adapter_import(repo: &mut Repo) {
    repo.edit(EXPORTS_RS, |text| text.replace("    sake_jit_imul_truncating => ", "    sake_jit_imul => "));
}

/// 自己試験: JavaScript が受け口へ sake_node.wasm の export を渡さなくなる。
pub(crate) fn unpassed_exports(repo: &mut Repo) {
    repo.edit(SAKE_MJS, |text| text.replace(JIT_EXPORTS, "filter(() => false)"));
}

/// 自己試験: JavaScript が無い関数を呼ぶ。
pub(crate) fn missing_export(repo: &mut Repo) {
    repo.edit(EXPORTS_RS, |text| text.replace("pub extern \"C\" fn sake_jit_scratch(", "pub extern \"C\" fn sake_scratch("));
}

/// 自己試験: JavaScript の記憶域の失敗の番号が Rust と食い違う。
pub(crate) fn storage_code(repo: &mut Repo) {
    repo.edit(SAKE_MJS, |text| text.replace("const NOT_EMPTY = 7;", "const NOT_EMPTY = 9;"));
}

/// 自己試験: 状態の記憶の大きさが食い違う。
pub(crate) fn state_size(repo: &mut Repo) {
    repo.edit(SAKE_MJS, |text| text.replace("const STATE_LEN = 272;", "const STATE_LEN = 108;"));
}
