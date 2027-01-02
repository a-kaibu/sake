//! 性能契約: 測った数 (数のゲートと同じ表) の間で、いつも成り立つべき関係。
//!
//! 数のゲート ([`crate::table::compare`]) は変更前より増えた数を見つけるが、ラベル perf-increase で増えるのを
//! 認めれば退行も通る。契約は認めても変わらない約束を書く: 「翻訳し終えた繰り返しは一回ごとに確保しない」
//! 「アドレス空間の対応が変わっても、コードの頁が変わらなければ訳し直さない」「大きな書き込みを少しずつ
//! 終えても、内容を一度しか写さない」「簡約は持ち上げごとに一度、読み出しを除いたときだけもう一度」。
//!
//! 一回ごとの費用は、回数だけ違う二つのシナリオ ([`crate::synth`]) の差で測る (起動・翻訳・後始末の費用は
//! 両方で同じなので消える)。破れた契約は、規則・場面・観測・期待・再現の手順を一行の JSON で返す
//! ([`Verdict::json`])。docs/perf.md に一覧と使い方。

use sake_meter::profile::Names;
use sake_meter::{Frame, Phase};

use crate::table::Table;
mod allocs;
use allocs::LOOPS;
pub use allocs::{PER_ITERATION, allocation_scenarios};
mod verdict;
pub use verdict::{Expect, Check, Verdict, value};
mod steady;
use steady::{steady, unchanged, per_call};
pub use steady::{nudge, phase_calls};

/// 一つの契約。
#[derive(Clone, Copy, Debug)]
pub struct Contract {
    /// 規則の名前。
    pub rule: &'static str,
    /// 場面の名前。
    pub case: &'static str,
    /// 守る約束。
    pub about: &'static str,
    /// 使うシナリオ (全て測ったときだけ確かめる)。
    pub scenarios: &'static [&'static str],
    /// 表から確かめを作る。
    pub check: fn(&Table) -> Vec<Check>,
    /// 自己試験: 守っている表を、この契約が破れたと言うべき形に変える。
    pub breaks: &'static [fn(&mut Table)],
}

/// 翻訳の数: 訳し直し・捨て・置き場を空にした回数・参照実行器へ落ちた回数。
const TRANSLATION: [&str; 9] = ["jit.translated", "jit.invalidated", "jit.flushes", "jit.optimized", "jit.interpreted", "fallback.cold", "fallback.unplaced", "fallback.inside", "fallback.short"];

/// 資源の量の最大 (体感の指標 experience.peak.*)。繰り返しても増えてはいけないもの。
const RESOURCES: [&str; 6] = ["experience.peak.handles", "experience.peak.objects", "experience.peak.timers", "experience.peak.ios", "experience.peak.backings", "experience.peak.guest_bytes"];

/// API の一回の呼び出しにかけてよいホストの CPU の命令の数の上限。互換層を通る API (翻訳したコードから出て、
/// 答えを書き、戻るまで) と、ゲストの中の kernelbase.dll が答える API (状態を読むだけの API と、競合しない
/// クリティカルセクションの出入り、列が空と分かっているときの PeekMessageA。翻訳したコードの中で済む)。
pub const API_CALL_INSTRUCTIONS: [(&str, &str, i128); 4] = [
    ("gateloop.1x.optimizing", "gateloop.2x.optimizing", 8_000),
    ("apiloop.1x.optimizing", "apiloop.2x.optimizing", 3_000),
    ("sectionloop.1x.optimizing", "sectionloop.2x.optimizing", 6_000),
    ("peekloop.1x.optimizing", "peekloop.2x.optimizing", 5_500),
];

/// 参照実行器の一命令あたりにかけてよいホストの CPU の命令の数 (compute.reference、命令の取り出しの頁を覚えて 778)。
/// 取り出しのたびに基準の経路を二度たどっていたときは 1,389。
pub const REFERENCE_STEP_INSTRUCTIONS: i128 = 950;

/// 繰り返しの一回の中の API の呼び出しの数 (どちらの繰り返しも二つ)。
const CALLS_PER_ITERATION: i128 = 2;

/// 全ての契約。
pub const CONTRACTS: [Contract; 12] = [
    Contract {
        rule: "no-leak",
        case: "api-loops",
        about: "API の繰り返し (状態を読む・空の列を覗く・クリティカルセクションに入って出る・頁の確保と解放・ファイルを作って書いて閉じる) を倍にしても、ハンドル・オブジェクト・タイマ・入出力・実体・ゲストのメモリの量の最大は増えない",
        scenarios: &["apiloop.1x.optimizing", "apiloop.2x.optimizing", "peekloop.1x.optimizing", "peekloop.2x.optimizing", "gateloop.1x.optimizing", "gateloop.2x.optimizing", "sectionloop.1x.optimizing", "sectionloop.2x.optimizing", "allocloop.1x.optimizing", "allocloop.2x.optimizing", "writeloop.1x.optimizing", "writeloop.2x.optimizing", "rewriteloop.1x.optimizing", "rewriteloop.2x.optimizing", "convertloop.1x.optimizing", "convertloop.2x.optimizing", "messageloop.1x.optimizing", "messageloop.2x.optimizing", "readloop.1x.optimizing", "readloop.2x.optimizing", "blitloop.1x.optimizing", "blitloop.2x.optimizing", "openloop.1x.optimizing", "openloop.2x.optimizing", "moduleloop.1x.optimizing", "moduleloop.2x.optimizing", "findloop.1x.optimizing", "findloop.2x.optimizing", "d3d9loop.1x.optimizing", "d3d9loop.2x.optimizing", "ddrawloop.1x.optimizing", "ddrawloop.2x.optimizing", "dsoundloop.1x.optimizing", "dsoundloop.2x.optimizing", "wndprocloop.1x.optimizing", "wndprocloop.2x.optimizing", "dibloop.1x.optimizing", "dibloop.2x.optimizing", "waveoutloop.1x.optimizing", "waveoutloop.2x.optimizing", "d3d11loop.1x.optimizing", "d3d11loop.2x.optimizing", "glloop.1x.optimizing", "glloop.2x.optimizing", "d3d8loop.1x.optimizing", "d3d8loop.2x.optimizing"],
        check: |table| LOOPS.iter().flat_map(|(once, twice)| unchanged(table, once, twice, &RESOURCES).into_iter().map(move |check| Check { name: format!("{once}: {}", check.name), ..check })).collect(),
        breaks: &[|table| nudge(table, "writeloop.2x.optimizing", "experience.peak.handles", 64), |table| nudge(table, "allocloop.2x.optimizing", "experience.peak.guest_bytes", 4096)],
    },
    Contract {
        rule: "steady-state",
        case: "ram-loop.baseline",
        about: "baseline で訳し終えた RAM の読み書きの繰り返しは、一回ごとに確保・翻訳・参照実行器・ホストの呼び出し・ブロックの呼び出しを増やさない",
        scenarios: &["ramloop.1x.baseline", "ramloop.2x.baseline"],
        check: |table| steady(table, "ramloop.1x.baseline", "ramloop.2x.baseline"),
        breaks: &[|table| nudge(table, "ramloop.2x.baseline", "allocs", 1), |table| nudge(table, "ramloop.2x.baseline", "jit.calls", 4096), |table| nudge(table, "ramloop.2x.baseline", "alloc_bytes", 4096)],
    },
    Contract {
        rule: "steady-state",
        case: "ram-loop.optimizing",
        about: "最適化の段で訳し終えた RAM の読み書きの繰り返しは、一回ごとに確保・翻訳・参照実行器・ホストの呼び出し・ブロックの呼び出しを増やさない",
        scenarios: &["ramloop.1x.optimizing", "ramloop.2x.optimizing"],
        check: |table| steady(table, "ramloop.1x.optimizing", "ramloop.2x.optimizing"),
        breaks: &[|table| nudge(table, "ramloop.2x.optimizing", "fallback.inside", 1), |table| nudge(table, "ramloop.2x.optimizing", "host.now", 1), |table| nudge(table, "ramloop.1x.optimizing", "jit.translated", -1)],
    },
    Contract {
        rule: "steady-state",
        case: "state-api-loop",
        about: "状態を読むだけの API (GetLastError・GetCurrentThreadId) の呼び出しは、訳し終えた後は一回ごとに確保せず、訳し直さない",
        scenarios: &["apiloop.1x.optimizing", "apiloop.2x.optimizing"],
        check: |table| {
            let mut checks = unchanged(table, "apiloop.1x.optimizing", "apiloop.2x.optimizing", &["allocs", "alloc_bytes"]);
            checks.extend(unchanged(table, "apiloop.1x.optimizing", "apiloop.2x.optimizing", &TRANSLATION));
            checks
        },
        breaks: &[|table| nudge(table, "apiloop.2x.optimizing", "allocs", 128), |table| nudge(table, "apiloop.2x.optimizing", "jit.invalidated", 2)],
    },
    Contract {
        rule: "api-cost",
        case: "api-calls",
        about: "互換層を通る API、状態を読むだけの API、競合しないクリティカルセクションの出入り、空の列を覗く PeekMessageA は、一回の呼び出しをホストの命令の上限 (API_CALL_INSTRUCTIONS) 以内で済ませる",
        scenarios: &["gateloop.1x.optimizing", "gateloop.2x.optimizing", "apiloop.1x.optimizing", "apiloop.2x.optimizing", "sectionloop.1x.optimizing", "sectionloop.2x.optimizing", "peekloop.1x.optimizing", "peekloop.2x.optimizing"],
        check: |table| API_CALL_INSTRUCTIONS.iter().map(|&(once, twice, limit)| Check { name: format!("{once}: 一回の呼び出しのホストの命令"), observed: per_call(table, once, twice), expect: Expect::AtMost(limit) }).collect(),
        breaks: &[|table| nudge(table, "gateloop.2x.optimizing", crate::table::INSTRUCTIONS, 1_100_000), |table| nudge(table, "apiloop.2x.optimizing", crate::table::INSTRUCTIONS, 400_000), |table| nudge(table, "sectionloop.2x.optimizing", crate::table::INSTRUCTIONS, 800_000), |table| nudge(table, "peekloop.2x.optimizing", crate::table::INSTRUCTIONS, 800_000)],
    },
    Contract {
        rule: "api-cost",
        case: "clock-reads",
        about: "API を呼ぶたびにホストの時計を読まない (V8 では読むたびに JS と Wasm を行き来する): 互換層を通る API を 128 回呼ぶ差で、時計を読む数の差は一回まで (実行した命令の数で CLOCK_STEPS ごとに読む)",
        scenarios: &["gateloop.1x.optimizing", "gateloop.2x.optimizing"],
        check: |table| {
            let reads = value(table, "gateloop.2x.optimizing", "host.now").saturating_sub(value(table, "gateloop.1x.optimizing", "host.now"));
            vec![Check { name: "host.now (128 回の呼び出しの差)".to_owned(), observed: reads, expect: Expect::AtMost(1) }]
        },
        breaks: &[|table| nudge(table, "gateloop.2x.optimizing", "host.now", 128)],
    },
    Contract {
        rule: "retranslate-only-when-needed",
        case: "virtual-alloc-loop",
        about: "頁の確保と解放 (VirtualAlloc・VirtualFree) でアドレス空間の対応が変わっても、コードの頁が変わらなければ翻訳したブロックを捨てず訳し直さない",
        scenarios: &["allocloop.1x.optimizing", "allocloop.2x.optimizing"],
        check: |table| unchanged(table, "allocloop.1x.optimizing", "allocloop.2x.optimizing", &TRANSLATION),
        breaks: &[|table| nudge(table, "allocloop.2x.optimizing", "jit.invalidated", 64), |table| nudge(table, "allocloop.2x.optimizing", "jit.translated", 64)],
    },
    Contract {
        rule: "retranslate-only-when-needed",
        case: "file-write-loop",
        about: "ファイルを作って書いて閉じる繰り返しは、訳し終えた後は訳し直さず、一回ごとにホストへ書いた 16 バイトだけを運ぶ",
        scenarios: &["writeloop.1x.optimizing", "writeloop.2x.optimizing"],
        check: |table| {
            let mut checks = unchanged(table, "writeloop.1x.optimizing", "writeloop.2x.optimizing", &TRANSLATION);
            let written = value(table, "writeloop.2x.optimizing", "host.write_bytes").saturating_sub(value(table, "writeloop.1x.optimizing", "host.write_bytes"));
            checks.push(Check { name: "host.write_bytes (一回ごとの差)".to_owned(), observed: written, expect: Expect::Equal(i128::from(crate::synth::CALLS) * 16) });
            checks
        },
        breaks: &[|table| nudge(table, "writeloop.2x.optimizing", "host.write_bytes", 16), |table| nudge(table, "writeloop.2x.optimizing", "jit.translated", 1)],
    },
    Contract {
        rule: "copy-once",
        case: "partial-write",
        about: "大きな書き込みをホストが 4 KiB ずつ終えても、続きのたびに残りを写さない: 一度に終えるときより増える確保は書き込みの大きさまで (4 倍の大きさで 4 倍まで)",
        scenarios: &["write.quarter.whole", "write.quarter.chunk4k", "write.full.whole", "write.full.chunk4k"],
        check: |table| {
            let extra = |size: &str| value(table, &format!("write.{size}.chunk4k"), "alloc_bytes").saturating_sub(value(table, &format!("write.{size}.whole"), "alloc_bytes"));
            let full = i128::from(crate::synth::WRITE);
            vec![
                Check { name: "alloc_bytes (4 KiB ずつ − 一度に、1 MiB)".to_owned(), observed: extra("full"), expect: Expect::AtMost(full) },
                Check { name: "alloc_bytes (4 KiB ずつ − 一度に、256 KiB)".to_owned(), observed: extra("quarter"), expect: Expect::AtMost(full / 4) },
            ]
        },
        breaks: &[|table| nudge(table, "write.full.chunk4k", "alloc_bytes", 1 << 21), |table| nudge(table, "write.quarter.chunk4k", "alloc_bytes", 1 << 19)],
    },
    Contract {
        rule: "pass-once",
        case: "optimizing-scenarios",
        about: "最適化の段は持ち上げたブロックごとに簡約と重複ロードの削減を一度ずつ行い、読み出しを除いたブロックだけをもう一度簡約する",
        scenarios: &["headless.optimizing", "compute.optimizing", "heap.optimizing", "gdi.optimizing"],
        check: |table| {
            let mut checks = Vec::new();
            for scenario in ["headless.optimizing", "compute.optimizing", "heap.optimizing", "gdi.optimizing"] {
                let lifts = value(table, scenario, &phase_calls(Phase::Lift));
                let simplified = value(table, scenario, &phase_calls(Phase::Simplify));
                let dedupes = value(table, scenario, &phase_calls(Phase::Dedupe));
                let deduped = value(table, scenario, "jit.deduped");
                checks.push(Check { name: format!("{scenario}: 簡約 − (持ち上げ + 読み出しを除いたブロック)"), observed: simplified.saturating_sub(lifts.saturating_add(deduped)), expect: Expect::Zero });
                checks.push(Check { name: format!("{scenario}: 重複ロードの削減 − 持ち上げ"), observed: dedupes.saturating_sub(lifts), expect: Expect::Zero });
            }
            checks
        },
        breaks: &[|table| nudge(table, "compute.optimizing", &phase_calls(Phase::Simplify), 1), |table| nudge(table, "heap.optimizing", &phase_calls(Phase::Dedupe), 1)],
    },
    Contract {
        rule: "reference-cost",
        case: "instruction-fetch",
        about: "参照実行器は命令を読むたびに基準の経路をたどらない (覚えた実行できる頁から読む): 計算の繰り返しの一命令あたりのホストの命令を REFERENCE_STEP_INSTRUCTIONS 以内で済ませる",
        scenarios: &["compute.reference"],
        check: |table| {
            let instructions = value(table, "compute.reference", crate::table::INSTRUCTIONS);
            let per_step = instructions.checked_div(value(table, "compute.reference", "steps")).unwrap_or(0);
            vec![Check { name: "compute.reference: 一命令あたりのホストの命令".to_owned(), observed: per_step, expect: Expect::AtMost(REFERENCE_STEP_INSTRUCTIONS) }]
        },
        breaks: &[|table| nudge(table, "compute.reference", crate::table::INSTRUCTIONS, 2_000_000_000)],
    },
    allocs::PER_ITERATION_ALLOCS,
];

/// 測った表 `table` で、使うシナリオを全て測った契約を確かめる。
///
/// # 契約
/// - 後: 使うシナリオの行が全て表にある契約ごとの結果 (CONTRACTS の順) @test(sake-bench tests::a_clean_table_keeps_every_contract)
#[must_use]
pub fn evaluate(table: &Table) -> Vec<Verdict> {
    CONTRACTS
        .into_iter()
        .filter(|contract| contract.scenarios.iter().all(|scenario| table.keys().any(|(known, _)| known == scenario)))
        .map(|contract| Verdict { contract, checks: (contract.check)(table) })
        .collect()
}
