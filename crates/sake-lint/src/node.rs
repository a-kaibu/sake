//! Node のホストの約束: Rust (crates/sake-node) と JavaScript (node/sake.mjs) の間の関数の名前と、
//! 状態の記憶の位置が一致すること。違えば、読み込みの時か、ブロックを呼んだ時に初めて壊れる。

use crate::{Repo, Report, Rule};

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

/// JavaScript の大文字・小文字の表を使う関数 (Windows 実機の表と違う)。
const JS_CASE_TABLES: [&str; 5] = ["toLowerCase", "toUpperCase", "toLocaleLowerCase", "toLocaleUpperCase", "localeCompare"];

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
            let name: String = piece.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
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

/// sake_node.wasm の import jit_call を、中継ぎの module (表 callers の欄 0 のつなぎの module の呼び口を呼ぶ) の
/// export で与える行。JavaScript の関数で与えると、ブロックに入るたびに Wasm と JavaScript の境を越え、実行量は
/// BigInt に、状態の記憶は JavaScript の写しになる (docs/measurements.md「ブロックを Wasm から直に呼ぶ」)。
const TRAMPOLINE_CALL: &str = "      jit_call: this.trampoline.exports.jit_call,";

/// Rust と JavaScript の関数の名前と、状態の記憶の位置が一致する。
pub fn node_contract(repo: &Repo, report: &mut Report) {
    let script = repo.text(SAKE_MJS);
    let imports = imported(repo.text(IMPORTS_RS));
    if imports.is_empty() {
        report.add(IMPORTS_RS, 1, "JavaScript が与える関数の宣言 (unsafe extern \"C\") が無い");
    }
    for (name, line) in &imports {
        if name == "jit_call" {
            if !script.contains(TRAMPOLINE_CALL) {
                report.add(IMPORTS_RS, *line, format!("jit_call を {SAKE_MJS} の中継ぎの module の export (`{}`) で与えていない: ブロックに入るたびに JavaScript を通る", TRAMPOLINE_CALL.trim()));
            }
        } else if !script.contains(&format!("      {name}: (")) {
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
    // JavaScript の大文字・小文字の表は Windows 実機の表と違う (Kelvin 記号と k など。guest/namecase.golden)。
    // 名前の照合は sake_node.wasm の sake_fold_unit (Rust の fold_name と同じ測った表) で行い、JavaScript の表は使わない。
    for (at, line) in script.lines().enumerate() {
        for word in JS_CASE_TABLES {
            if line.contains(word) {
                report.add(SAKE_MJS, at.saturating_add(1), format!("`{word}` は Windows と違う大文字・小文字の表。名前は sake_fold_unit で畳む"));
            }
        }
    }
    if !script.contains("exports.sake_fold_unit") || !exports.contains("pub extern \"C\" fn sake_fold_unit(") {
        report.add(SAKE_MJS, 1, format!("名前の照合が {EXPORTS_RS} の sake_fold_unit (測った大文字の表) を使っていない"));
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
/// 予算が上限を持つ内訳と、それを含む内訳 (合計に足さない)。どれも node/bench.mjs が測る。
const PARTS: [(&str, &str); 6] =
    [("process", ""), ("v8_heap", "process"), ("runtime", "process"), ("engine", "process"), ("guest", "runtime"), ("jit", "runtime")];

/// CI が性能のゲートを走らせ、記憶の予算が全ての内訳に上限を持ち、基準が測った値を持つ。
pub fn bench_gate(repo: &Repo, report: &mut Report) {
    let ci = repo.text(crate::rules::CI).replace("\r\n", "\n");
    if !ci.contains("        run: scripts/ci/bench.sh\n") {
        report.add(crate::rules::CI, 1, "CI が性能のゲート (scripts/ci/bench.sh) を走らせていない");
    }
    let budget = repo.text(BUDGET);
    for (part, within) in PARTS {
        let line = budget.lines().find(|line| line.trim_start().starts_with(&format!("\"{part}\": {{ \"max_bytes\": ")));
        match line {
            None => report.add(BUDGET, 1, format!("記憶の予算に {part} の上限 (max_bytes) が無い")),
            Some(line) if line.contains("\"max_bytes\": 0,") => report.add(BUDGET, 1, format!("記憶の予算の {part} の上限が 0")),
            Some(line) if !within.is_empty() && !line.contains(&format!("\"within\": \"{within}\"")) => {
                report.add(BUDGET, 1, format!("記憶の予算の {part} は {within} の中にあるのに within が無い (合計で二度数える)"));
            }
            Some(_) => {}
        }
    }
    let mjs = repo.text(BENCH_MJS);
    // 予算に書いた内訳はどれも測る (レビュー 4db864a F03: 画像・音声・記録は測らずに予算だけあった)。
    for (part, _) in PARTS {
        if !mjs.contains(&format!("    {part}: values.")) {
            report.add(BENCH_MJS, 1, format!("性能のゲートが記憶の予算の {part} を測っていない"));
        }
    }
    // 記憶は繰り返した回の最大と比べる (最後の回では、途中の山を見逃す)。
    for (at, line) in mjs.lines().enumerate() {
        if line.contains("_bytes: ") && line.contains("last.") {
            report.add(BENCH_MJS, at.saturating_add(1), "記憶の値を最後の回からとっている。繰り返した回の最大 (most) をとる");
        }
    }
    // 時間の退行は同じ機械で変更前と交互に測る (F02)。
    if !repo.text(BENCH).contains("\"ab\": {") || !mjs.contains("bench.ab.max_ratio") || !repo.text(BENCH_SH).contains("--against") {
        report.add(BENCH_SH, 1, "性能のゲートが変更前と交互に測った時間の比 (--against と bench.ab) を確かめていない");
    }
    // 契約を確かめてから基準を書き直す (F02: 予算を破った値で基準を書いていた)。
    if !mjs.contains("if (update) {\n  if (contracts.length > 0) {") {
        report.add(BENCH_MJS, 1, "--update が契約 (記憶の予算・時間の比) を確かめる前に基準を書き直す");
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
    if !repo.text(BENCH_SH).contains("target/release/sake bench") {
        report.add(BENCH_SH, 1, "CI の性能のゲートが数のゲートと性能契約 (sake-bench) を走らせていない");
    }
    // 数の表はリポジトリに置かず、変更前の作業木で同じ機械が測った数と照らす (PR ごとに書き直す表が衝突の元だった)。
    for (path, _) in repo.under(COUNTS_DIRS[0], "").chain(repo.under(COUNTS_DIRS[1], "")) {
        report.add(path, 1, "数のゲートの表をリポジトリに置いている。表は CI が変更前の作業木で測る (scripts/ci/bench.sh)");
    }
    let sh = repo.text(BENCH_SH);
    if !sh.contains(BEFORE_COUNTS) || !sh.contains(AGAINST_BEFORE) {
        report.add(BENCH_SH, 1, "数のゲートが変更前の作業木で測った表と照らしていない (--update --table \"$before_counts\" と --table \"$before_counts\")");
    }
    bench_time(repo, &ci, sh, report);
}

/// sake-bench が Cachegrind の下の実行を CPU の数だけ同時に動かす式 (一つずつ動かすと bench のジョブの大半が待ちになった)。
const PARALLEL_COUNTS: [&str; 2] = ["fn instructions(names: &[&str]) -> Result<Vec<u64>, String>", "std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)"];
/// sake-bench のコマンド。
const BENCH_COMMAND: &str = "crates/sake-bench/src/command.rs";
/// ゲートの効き目を確かめる実行が、測り直さずに上で測った値を使う引数。
const MEASURED: &str = "--measured \"$result\"";
/// 変更前の成果物を prepare.yml が残したキャッシュから使う行と、CI のキャッシュの読み書き。
const BUILT_REUSE: &str = "cp \"$built/$base/sake\" \"$before_sake\"";
const BUILT_RESTORE: &str = "key: sake-bench-built-${{ steps.base.outputs.sha }}";
const PREPARE: &str = ".github/workflows/prepare.yml";
/// main の全てのコミットで (走っている間に続けてマージしても飛ばさずに) 成果物を作り、残す。
const BUILT_SAVE: [&str; 3] = ["on:\n  push:\n    branches: [main]\n\npermissions:", "        run: scripts/ci/bench-built.sh\n", "          key: sake-bench-built-${{ github.sha }}\n"];
/// 性能のゲートも同じ台本で作る (作り方が違うと、前後の比較が設定の差を測る)。
const BUILT_SAME: &str = "\nscripts/ci/bench-built.sh\n";

/// bench のジョブの時間 (2026-12-20 こた「今後はbenchがネックに」): Cachegrind を同時に動かし、変更前の成果物を main の
/// コミットごとに先に作った (prepare.yml) キャッシュから使い、ゲートの効き目の確認はシナリオを動かし直さない。
fn bench_time(repo: &Repo, ci: &str, sh: &str, report: &mut Report) {
    let command = repo.text(BENCH_COMMAND);
    if PARALLEL_COUNTS.iter().any(|needle| !command.contains(needle)) || command.contains("fn instructions(name: &str)") {
        report.add(BENCH_COMMAND, 1, "sake-bench が Cachegrind の下の実行を CPU の数だけ同時に動かしていない (fn instructions(names) と available_parallelism)");
    }
    for (at, line) in sh.lines().enumerate() {
        let checks_gate = ["SAKE_BENCH=", "SAKE_BUDGET=", "SAKE_BENCH_SLOWDOWN="].iter().any(|word| line.contains(word));
        if checks_gate && line.contains("node node/bench.mjs") && !line.contains("--update") && !line.contains(MEASURED) {
            report.add(BENCH_SH, at.saturating_add(1), "ゲートの効き目の確認がシナリオを動かし直している。上で測った値を --measured \"$result\" で渡す");
        }
        if line.contains("SAKE_BENCH_SLOWDOWN=") && !line.contains("--ab-only ") {
            report.add(BENCH_SH, at.saturating_add(1), "前後の比較の効き目の確認が全てのシナリオを測り直している。--ab-only で一つにする");
        }
    }
    let prepare = repo.text(PREPARE);
    if !sh.contains(BUILT_REUSE) || !sh.contains(BUILT_SAME) || !ci.contains(BUILT_RESTORE) {
        report.add(BENCH_SH, 1, "変更前の sake_node.wasm と sake を prepare.yml が残したキャッシュ (sake-bench-built-<sha>) から使っていないか、変更後を同じ台本 (bench-built.sh) で作っていない");
    }
    if BUILT_SAVE.iter().any(|needle| !prepare.contains(needle)) || prepare.contains("concurrency:") {
        report.add(PREPARE, 1, "main の全てのコミットの sake_node.wasm と sake をキャッシュ (sake-bench-built-<sha>) に残していない (無いと、bench のジョブごとに 3 分かけて変更前を作り直す)");
    }
}

/// 自己試験: Cachegrind の下の実行を一つずつ動かす。
pub(crate) fn serial_counts(repo: &mut Repo) {
    repo.edit(BENCH_COMMAND, |text| text.replace(PARALLEL_COUNTS[1], "1"));
}

/// 自己試験: ゲートの効き目の確認が測り直す。
pub(crate) fn remeasured_gate_check(repo: &mut Repo) {
    repo.edit(BENCH_SH, |text| text.replacen(&format!("node node/bench.mjs \"$wasm\" \"$guests\" {MEASURED}; then"), "node node/bench.mjs \"$wasm\" \"$guests\"; then", 1));
}

/// 自己試験: 前後の比較の効き目の確認が全てのシナリオを測る。
pub(crate) fn every_ab_slowed(repo: &mut Repo) {
    repo.edit(BENCH_SH, |text| text.replace(" --ab-only headless_v8", ""));
}

/// 自己試験: main のコミットの成果物を残さない。
pub(crate) fn unsaved_built(repo: &mut Repo) {
    repo.edit(PREPARE, |text| text.replace("key: sake-bench-built-${{ github.sha }}", "key: sake-bench-built-none"));
}

/// 自己試験: 続けてマージしたコミットの成果物を飛ばす。
pub(crate) fn skipped_built(repo: &mut Repo) {
    repo.edit(PREPARE, |text| text.replace("\njobs:\n", "\nconcurrency:\n  group: prepare\n\njobs:\n"));
}

/// 自己試験: 変更後を、変更前と違う作り方で作る。
pub(crate) fn built_differently(repo: &mut Repo) {
    repo.edit(BENCH_SH, |text| text.replace(BUILT_SAME, "\ncargo build --locked -p sake-cli\n"));
}

/// リポジトリに置かない数の表 (以前の置き場所)。
const COUNTS_DIRS: [&str; 2] = ["docs/perf-counts/", "docs/codegen/"];
/// 変更前の作業木で数の表を作る行。
const BEFORE_COUNTS: &str = "(cd \"$before\" && target/release/sake bench --update --table \"$before_counts\")";
/// 変更後の数を変更前の表と照らす引数。
const AGAINST_BEFORE: &str = "gate=(--table \"$before_counts\")";

/// 自己試験: 数の表をリポジトリに置く。
pub(crate) fn committed_counts(repo: &mut Repo) {
    repo.edit("docs/perf-counts/headless.optimizing.tsv", |_| "allocs\t1\n".to_owned());
}

/// 自己試験: 数のゲートが変更前の表でなく、決まった表と照らす。
pub(crate) fn counts_not_from_before(repo: &mut Repo) {
    repo.edit(BENCH_SH, |text| text.replace(AGAINST_BEFORE, "gate=(--table docs/perf-counts)"));
}

/// CI の性能のゲートのスクリプト。
const BENCH_SH: &str = "scripts/ci/bench.sh";

/// 自己試験: 実行時間を基準の時間と比べる。
pub(crate) fn absolute_time_gate(repo: &mut Repo) {
    repo.edit(crate::node::BENCH_MJS, |text| text.replacen("const failures = [...contracts];\n", "const failures = [...contracts];\nconst late = (key, values, baseline) => values[key] > baseline[key] * 1.75;\n", 1));
}

/// 自己試験: CI の性能のゲートが sake-bench を走らせない。
pub(crate) fn no_counts_gate(repo: &mut Repo) {
    repo.edit(BENCH_SH, |text| text.replace("target/release/sake bench", "true"));
}

/// 自己試験: CI が性能のゲートを走らせなくなる。
pub(crate) fn no_bench_job(repo: &mut Repo) {
    repo.edit(crate::rules::CI, |text| text.replace("        run: scripts/ci/bench.sh\n", "        run: true\n"));
}

/// 自己試験: jit_call を JavaScript の関数で与える。
pub(crate) fn javascript_call(repo: &mut Repo) {
    repo.edit(SAKE_MJS, |text| text.replace(TRAMPOLINE_CALL, "      jit_call: (index, statePtr, budget) => -1,"));
}

/// 自己試験: JIT の予算が消える。
pub(crate) fn no_jit_budget(repo: &mut Repo) {
    repo.edit(BUDGET, |text| text.lines().filter(|line| !line.trim_start().starts_with("\"jit\": {")).flat_map(|line| [line, "
"]).collect());
}

/// 自己試験: 記憶の値を最後の回からとる。
pub(crate) fn last_run_memory(repo: &mut Repo) {
    repo.edit(BENCH_MJS, |text| text.replace("engine_bytes: most((result) => result.engineBytes),", "engine_bytes: last.engineBytes,"));
}

/// 自己試験: 変更前と交互に測らなくなる。
pub(crate) fn no_ab(repo: &mut Repo) {
    repo.edit(BENCH_SH, |text| text.replace("--against", "--update"));
}

/// 自己試験: 契約を確かめずに基準を書き直す。
pub(crate) fn update_before_contracts(repo: &mut Repo) {
    repo.edit(BENCH_MJS, |text| text.replace("if (update) {\n  if (contracts.length > 0) {", "if (update) {\n  if (false) {"));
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

/// 自己試験: JavaScript のホストが名前を JavaScript の小文字の表で畳む。
pub(crate) fn js_case_table(repo: &mut Repo) {
    repo.edit(SAKE_MJS, |text| text.replace("String.fromCharCode(foldUnit(unit))", "String.fromCharCode(unit).toLowerCase()"));
}

/// 自己試験: JavaScript のホストが測った大文字の表を使わない。
pub(crate) fn js_fold_unused(repo: &mut Repo) {
    repo.edit(SAKE_MJS, |text| text.replace("instance.exports.sake_fold_unit", "instance.exports.sake_fold"));
}

/// 自己試験: JavaScript の記憶域の失敗の番号が Rust と食い違う。
pub(crate) fn storage_code(repo: &mut Repo) {
    repo.edit(SAKE_MJS, |text| text.replace("const NOT_EMPTY = 7;", "const NOT_EMPTY = 9;"));
}

/// 自己試験: 状態の記憶の大きさが食い違う。
pub(crate) fn state_size(repo: &mut Repo) {
    repo.edit(SAKE_MJS, |text| text.replace("const STATE_LEN = 444;", "const STATE_LEN = 108;"));
}

/// 規則。
pub(crate) const BENCH_RULE: Rule = Rule {
    id: "bench-gate", kind: crate::Kind::Structure,
    about: "CI が性能のゲート (Node のゲートと sake-bench の数のゲート・性能契約) を走らせ、記憶の予算が測る内訳 (プロセスの RSS・V8 のヒープ・線形メモリ・実行器・guest・JIT) の全てに上限を持ち (中にある内訳は合計で二度数えない)、記憶は繰り返した回の最大と比べ、時間は変更前と同じ機械で交互に測った比で確かめ、数の表はリポジトリに置かず変更前の作業木で測った数と照らし、--update は契約を確かめてから基準を書き直す。ジョブの時間のため、Cachegrind は CPU の数だけ同時に動かし、変更前の成果物は main のコミットごとに先に作ったキャッシュから使い、ゲートの効き目の確認はシナリオを動かし直さない",
    check: bench_gate,
    breaks: &[
        no_bench_job,
        no_jit_budget,
        |repo| repo.edit(BUDGET, |text| text.replace(&["\"guest\": { \"max_bytes\": 536870912, \"wit", "hin\": \"runtime\""].concat(), "\"guest\": { \"max_bytes\": 536870912")),
        last_run_memory,
        no_ab,
        update_before_contracts,
        |repo| repo.edit(BENCH, |text| text.replace(&["\"speed", "ups\": ["].concat(), "\"ratios\": [")),
        absolute_time_gate,
        no_counts_gate,
        committed_counts,
        counts_not_from_before,
        serial_counts,
        remeasured_gate_check,
        every_ab_slowed,
        unsaved_built, skipped_built, built_differently,
    ],
};
