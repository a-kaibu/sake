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

/// 期待。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expect {
    /// ちょうど 0 (一回ごとの差なら、増えも減りもしない)。
    Zero,
    /// この値以下。
    AtMost(i128),
    /// この値に等しい。
    Equal(i128),
}

impl Expect {
    /// `observed` が期待どおりか。
    ///
    /// # 契約
    /// - 後: Zero なら 0、AtMost(n) なら n 以下、Equal(n) なら n のとき `true` @test(sake-bench tests::every_contract_detects_each_of_its_breakages)
    #[must_use]
    pub const fn holds(self, observed: i128) -> bool {
        match self {
            Expect::Zero => observed == 0,
            Expect::AtMost(limit) => observed <= limit,
            Expect::Equal(value) => observed == value,
        }
    }

    /// 期待の書き方 (診断の `expected` の値)。
    ///
    /// # 契約
    /// - 後: `== 0`・`<= n`・`== n` @test(sake-bench tests::a_broken_contract_reports_one_json_line)
    #[must_use]
    pub fn text(self) -> String {
        match self {
            Expect::Zero => "== 0".to_owned(),
            Expect::AtMost(limit) => format!("<= {limit}"),
            Expect::Equal(value) => format!("== {value}"),
        }
    }
}

/// 一つの確かめ: 観測した値と期待。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    /// 観測の名前 (表の数の名前、または差・比の説明)。
    pub name: String,
    /// 観測した値 (差は負にもなる)。
    pub observed: i128,
    /// 期待。
    pub expect: Expect,
}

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

/// 一つの契約を確かめた結果。
#[derive(Clone, Debug)]
pub struct Verdict {
    /// 契約。
    pub contract: Contract,
    /// 確かめ。
    pub checks: Vec<Check>,
}

impl Verdict {
    /// 破れた確かめ。
    ///
    /// # 契約
    /// - 後: 期待どおりでない確かめ (確かめの順) @test(sake-bench tests::every_contract_detects_each_of_its_breakages)
    pub fn broken(&self) -> impl Iterator<Item = &Check> {
        self.checks.iter().filter(|check| !check.expect.holds(check.observed))
    }

    /// 契約を守ったか。
    ///
    /// # 契約
    /// - 後: 破れた確かめが無ければ `true` @test(sake-bench tests::every_contract_detects_each_of_its_breakages)
    #[must_use]
    pub fn holds(&self) -> bool {
        self.broken().next().is_none()
    }

    /// 診断の一行の JSON: 規則・場面・結果・破れた観測と期待・証拠 (シナリオと再現の手順)。守っていれば
    /// 観測と期待の全てを書く。
    ///
    /// # 契約
    /// - 後: `{"rule":…,"case":…,"result":"ok"|"contract_violation","about":…,"observed":{…},"expected":{…},"evidence":{"scenarios":[…],"reproduce":…}}` @test(sake-bench tests::a_broken_contract_reports_one_json_line)
    #[must_use]
    pub fn json(&self) -> String {
        let holds = self.holds();
        let shown: Vec<&Check> = if holds { self.checks.iter().collect() } else { self.broken().collect() };
        let mut out = String::new();
        out.push_str(&format!("{{\"rule\":{},\"case\":{},\"result\":\"{}\",\"about\":{}", quote(self.contract.rule), quote(self.contract.case), if holds { "ok" } else { "contract_violation" }, quote(self.contract.about)));
        let fields = |out: &mut String, key: &str, value: fn(&Check) -> String| {
            out.push_str(&format!(",\"{key}\":{{"));
            for (index, check) in shown.iter().enumerate() {
                out.push_str(&format!("{}{}:{}", if index == 0 { "" } else { "," }, quote(&check.name), value(check)));
            }
            out.push('}');
        };
        fields(&mut out, "observed", |check| check.observed.to_string());
        fields(&mut out, "expected", |check| quote(&check.expect.text()));
        let scenarios: Vec<String> = self.contract.scenarios.iter().map(|name| quote(name)).collect();
        let reproduce: Vec<String> = self.contract.scenarios.iter().map(|name| format!("target/release/sake bench --no-instructions --only {name}")).collect();
        out.push_str(&format!(",\"evidence\":{{\"scenarios\":[{}],\"reproduce\":{}}}}}", scenarios.join(","), quote(&reproduce.join(" && "))));
        out
    }
}

/// JSON の文字列。
///
/// # 契約
/// - 後: 引用符で囲み、引用符・逆斜線・制御文字を逃がした JSON の文字列 @test(sake-bench tests::a_broken_contract_reports_one_json_line)
fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if u32::from(c) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", u32::from(c)));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// 表の値 (無ければ 0)。
///
/// # 契約
/// - 後: (scenario, name) の値。行が無ければ 0 @test(sake-bench tests::every_contract_detects_each_of_its_breakages)
#[must_use]
pub fn value(table: &Table, scenario: &str, name: &str) -> i128 {
    table.get(&(scenario.to_owned(), name.to_owned())).map_or(0, |value| i128::from(*value))
}

/// 段 `phase` に入った回数の行の名前 (記録器の枠の名前と同じ)。
///
/// # 契約
/// - 後: `calls [段] <段の名前>` @test(sake-bench tests::every_contract_detects_each_of_its_breakages)
#[must_use]
pub fn phase_calls(phase: Phase) -> String {
    format!("calls {}", Names::default().label(Frame::Phase(phase)))
}

/// 一回ごとに変わってよい数: 実行した命令の数と、翻訳したコードが実行した命令の数。ホストの CPU の
/// 命令の数は数のゲートが見る。バイト数の行は即値の符号の長さで数バイト変わるので、[`BYTES_SLACK`] まで許す。
const PER_ITERATION_GROWS: [&str; 4] = ["steps", "jit.compiled", "jit.optimized_steps", crate::table::INSTRUCTIONS];
/// 回数の即値の符号の長さで変わってよいバイト数。
const BYTES_SLACK: i128 = 16;

/// 回数だけ違う二つのシナリオ `once` と `twice` の、一回ごとに増えてはならない全ての行の差。
///
/// # 契約
/// - 後: 両方の表の行の名前の和のうち、増えてよい数を除いた各行の差 (twice − once)。バイト数の行は差の絶対値から BYTES_SLACK を引いた値 (0 未満なら 0) @test(sake-bench tests::every_contract_detects_each_of_its_breakages)
fn steady(table: &Table, once: &str, twice: &str) -> Vec<Check> {
    let names: std::collections::BTreeSet<&str> = table.keys().filter(|(scenario, _)| scenario == once || scenario == twice).map(|(_, name)| name.as_str()).collect();
    names
        .into_iter()
        .filter(|name| !PER_ITERATION_GROWS.contains(name))
        .map(|name| {
            let diff = value(table, twice, name).saturating_sub(value(table, once, name));
            let observed = if name.contains("bytes") { diff.saturating_abs().saturating_sub(BYTES_SLACK).max(0) } else { diff };
            Check { name: format!("{name} (一回ごとの差)"), observed, expect: Expect::Zero }
        })
        .collect()
}

/// 名前 `names` の行の差 (twice − once) が 0。
///
/// # 契約
/// - 後: names の各行について、差を観測とし 0 を期待する確かめ @test(sake-bench tests::every_contract_detects_each_of_its_breakages)
fn unchanged(table: &Table, once: &str, twice: &str, names: &[&str]) -> Vec<Check> {
    names.iter().map(|name| Check { name: format!("{name} (一回ごとの差)"), observed: value(table, twice, name).saturating_sub(value(table, once, name)), expect: Expect::Zero }).collect()
}

/// 翻訳の数: 訳し直し・捨て・置き場を空にした回数・参照実行器へ落ちた回数。
const TRANSLATION: [&str; 9] = ["jit.translated", "jit.invalidated", "jit.flushes", "jit.optimized", "jit.interpreted", "fallback.cold", "fallback.unplaced", "fallback.inside", "fallback.short"];

/// 資源の量の最大 (体感の指標 experience.peak.*)。繰り返しても増えてはいけないもの。
const RESOURCES: [&str; 6] = ["experience.peak.handles", "experience.peak.objects", "experience.peak.timers", "experience.peak.ios", "experience.peak.backings", "experience.peak.guest_bytes"];

/// 繰り返しの組 (一回と二回)。
const LOOPS: [(&str, &str); 6] = [
    ("apiloop.1x.optimizing", "apiloop.2x.optimizing"),
    ("peekloop.1x.optimizing", "peekloop.2x.optimizing"),
    ("gateloop.1x.optimizing", "gateloop.2x.optimizing"),
    ("sectionloop.1x.optimizing", "sectionloop.2x.optimizing"),
    ("allocloop.1x.optimizing", "allocloop.2x.optimizing"),
    ("writeloop.1x.optimizing", "writeloop.2x.optimizing"),
];

/// API の一回の呼び出しにかけてよいホストの CPU の命令の数の上限。
///
/// 互換層を通る API (翻訳したコードから出て、
/// 答えを書き、戻るまで) と、ゲストの中の kernelbase.dll が答える API (状態を読むだけの API と、競合しない
/// クリティカルセクションの出入り、列が空と分かっているときの PeekMessageA。翻訳したコードの中で済む)。
///
/// 物差しは、輪で命令を配る wasmi (Cargo.toml の portable-dispatch) の下の数: 8,050・4,740・8,966・8,299。末尾で飛ぶ wasmi では
/// 同じ sake が 6,798・2,753・4,738・4,436 になる。物差しを変えた PR では、CI がこの契約を必ず測る (scripts/ci/affected.py の gauge)。
pub const API_CALL_INSTRUCTIONS: [(&str, &str, i128); 4] = [
    ("gateloop.1x.optimizing", "gateloop.2x.optimizing", 8_800),
    ("apiloop.1x.optimizing", "apiloop.2x.optimizing", 5_200),
    ("sectionloop.1x.optimizing", "sectionloop.2x.optimizing", 9_800),
    ("peekloop.1x.optimizing", "peekloop.2x.optimizing", 9_100),
];

/// 参照実行器の一命令あたりにかけてよいホストの CPU の命令の数 (compute.reference、命令の取り出しの頁を覚えて 778)。
/// 取り出しのたびに基準の経路を二度たどっていたときは 1,389。
pub const REFERENCE_STEP_INSTRUCTIONS: i128 = 950;

/// 繰り返しの一回の中の API の呼び出しの数 (どちらの繰り返しも二つ)。
const CALLS_PER_ITERATION: i128 = 2;

/// 回数だけ違う二つのシナリオの、API の一回の呼び出しあたりのホストの命令の数 (差を呼び出しの数で割る)。
///
/// # 契約
/// - 後: (twice − once の命令の数) を CALLS × CALLS_PER_ITERATION で割った値 @test(sake-bench tests::every_contract_detects_each_of_its_breakages)
fn per_call(table: &Table, once: &str, twice: &str) -> i128 {
    let calls = i128::from(crate::synth::CALLS).saturating_mul(CALLS_PER_ITERATION);
    value(table, twice, crate::table::INSTRUCTIONS).saturating_sub(value(table, once, crate::table::INSTRUCTIONS)).checked_div(calls).unwrap_or(0)
}

/// 表の一行を `delta` だけ変える (自己試験)。
///
/// # 契約
/// - 後: (scenario, name) の値に delta を足す (行が無ければ delta の行を作る。0 で止まる)
/// - 変える: table
pub fn nudge(table: &mut Table, scenario: &str, name: &str, delta: i64) {
    let cell = table.entry((scenario.to_owned(), name.to_owned())).or_insert(0);
    *cell = cell.saturating_add_signed(delta);
}

/// 全ての契約。
pub const CONTRACTS: [Contract; 11] = [
    Contract {
        rule: "no-leak",
        case: "api-loops",
        about: "API の繰り返し (状態を読む・空の列を覗く・クリティカルセクションに入って出る・頁の確保と解放・ファイルを作って書いて閉じる) を倍にしても、ハンドル・オブジェクト・タイマ・入出力・実体・ゲストのメモリの量の最大は増えない",
        scenarios: &["apiloop.1x.optimizing", "apiloop.2x.optimizing", "peekloop.1x.optimizing", "peekloop.2x.optimizing", "gateloop.1x.optimizing", "gateloop.2x.optimizing", "sectionloop.1x.optimizing", "sectionloop.2x.optimizing", "allocloop.1x.optimizing", "allocloop.2x.optimizing", "writeloop.1x.optimizing", "writeloop.2x.optimizing"],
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
        breaks: &[|table| nudge(table, "gateloop.2x.optimizing", crate::table::INSTRUCTIONS, 1_400_000), |table| nudge(table, "apiloop.2x.optimizing", crate::table::INSTRUCTIONS, 800_000), |table| nudge(table, "sectionloop.2x.optimizing", crate::table::INSTRUCTIONS, 1_400_000), |table| nudge(table, "peekloop.2x.optimizing", crate::table::INSTRUCTIONS, 1_400_000)],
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
