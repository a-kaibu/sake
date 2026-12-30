//! 契約の値の比べ方。

use super::*;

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
pub(super) fn steady(table: &Table, once: &str, twice: &str) -> Vec<Check> {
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
pub(super) fn unchanged(table: &Table, once: &str, twice: &str, names: &[&str]) -> Vec<Check> {
    names.iter().map(|name| Check { name: format!("{name} (一回ごとの差)"), observed: value(table, twice, name).saturating_sub(value(table, once, name)), expect: Expect::Zero }).collect()
}

/// 回数だけ違う二つのシナリオの、API の一回の呼び出しあたりのホストの命令の数 (差を呼び出しの数で割る)。
///
/// # 契約
/// - 後: (twice − once の命令の数) を CALLS × CALLS_PER_ITERATION で割った値 @test(sake-bench tests::every_contract_detects_each_of_its_breakages)
pub(super) fn per_call(table: &Table, once: &str, twice: &str) -> i128 {
    let calls = i128::from(crate::synth::CALLS).saturating_mul(CALLS_PER_ITERATION);
    value(table, twice, crate::table::INSTRUCTIONS).saturating_sub(value(table, once, crate::table::INSTRUCTIONS)).checked_div(calls).unwrap_or(0)
}

/// 表の一行を `delta` だけ変える (自己試験)。
pub fn nudge(table: &mut Table, scenario: &str, name: &str, delta: i64) {
    let cell = table.entry((scenario.to_owned(), name.to_owned())).or_insert(0);
    *cell = cell.saturating_add_signed(delta);
}
