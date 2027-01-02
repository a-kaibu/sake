//! sake-bench の試験。

use proptest::prelude::*;

use crate::scenarios::{SCENARIOS, add_plain, add_profile, find, plain_run, recorded_run};
use crate::table::{Comparison, INSTRUCTIONS, Increase, Table, compare, read, write};
use crate::tally::Crossings;

/// 表の行 (シナリオ、数の名前、値)。
type Rows<'a> = &'a [(&'a str, &'a str, u64)];

/// 表を作る。
fn table(rows: &[(&str, &str, u64)]) -> Table {
    rows.iter().map(|(scenario, name, value)| (((*scenario).to_owned(), (*name).to_owned()), *value)).collect()
}

#[test]
fn a_table_round_trips_and_refuses_bad_rows() {
    let original = table(&[("a.x", "steps", 10), ("a.x", "calls [段] 実行", 3), ("b", INSTRUCTIONS, 7)]);
    let mut back = Table::new();
    for scenario in ["a.x", "b"] {
        assert_eq!(read(scenario, &write(&original, scenario), &mut back), Ok(()));
    }
    assert_eq!(back, original);
    let refused = |text: &str| read("s", text, &mut Table::new()).unwrap_err();
    assert!(refused("a\n").contains("s の 1 行目"));
    assert!(refused("# 見出し\nb\tc\n").contains("2 行目"));
    assert!(read("s", "a\t1\td\n", &mut Table::new()).is_err());
    assert!(refused("a\t1\na\t2\n").contains("二度"));
}

#[test]
fn the_gate_refuses_increases_and_reports_the_rest() {
    let before = table(&[("s", "steps", 100), ("s", "allocs", 5), ("s", INSTRUCTIONS, 1000)]);
    let refused: [(Rows<'_>, &str); 3] = [
        (&[("s", "steps", 101), ("s", "allocs", 5), ("s", INSTRUCTIONS, 1000)], "増えた"),
        (&[("s", "steps", 100), ("s", "allocs", 5), ("s", INSTRUCTIONS, 1051)], "上限"),
        (&[("s", "steps", 100), ("s", "allocs", 6), ("s", INSTRUCTIONS, 1000)], "増えた"),
    ];
    for (measured, reason) in refused {
        let out = compare(&before, &table(measured), &Table::new(), None, Increase::Refused);
        assert!(out.failures.iter().any(|failure| failure.contains(reason)), "{reason}: {out:?}");
        // 増加を認めれば落とさず、報告に残す。
        let allowed = compare(&before, &table(measured), &Table::new(), None, Increase::Allowed);
        assert!(allowed.failures.is_empty() && allowed.notes.iter().any(|note| note.contains(reason) && note.contains("認めた")), "{reason}: {allowed:?}");
    }
    let reported: [(Rows<'_>, &str); 3] = [
        (&[("s", "steps", 99), ("s", "allocs", 5), ("s", INSTRUCTIONS, 1000)], "減った"),
        (&[("s", "steps", 100), ("s", "allocs", 5), ("s", INSTRUCTIONS, 1000), ("s", "host.now", 1)], "新しい数"),
        (&[("s", "steps", 100), ("s", INSTRUCTIONS, 1000)], "測らなくなった"),
    ];
    for (measured, reason) in reported {
        let out = compare(&before, &table(measured), &Table::new(), None, Increase::Refused);
        assert!(out.failures.is_empty() && out.notes.iter().any(|note| note.contains(reason)), "{reason}: {out:?}");
    }
    // 命令の数は上限の中なら揺れても落ちない (CPU ごとの C ライブラリの違い)。
    assert!(compare(&before, &table(&[("s", "steps", 100), ("s", "allocs", 5), ("s", INSTRUCTIONS, 1050)]), &Table::new(), None, Increase::Refused).failures.is_empty());
    // 一つのシナリオだけを照らすときは、他のシナリオを測らなくなったとは言わない。
    let two = table(&[("s", "steps", 1), ("t", "steps", 2)]);
    assert_eq!(compare(&two, &table(&[("s", "steps", 1)]), &Table::new(), Some("s"), Increase::Refused), Comparison::default());
    assert!(!compare(&two, &table(&[("s", "steps", 1)]), &Table::new(), None, Increase::Refused).notes.is_empty());
}

proptest! {
    /// 同じ数なら何も言わず、どれか一つの数 (命令の数でない) を増やせば必ず一つだけ落ち、減らせば落ちずに一つだけ報告する。
    #[test]
    fn the_gate_fails_exactly_on_increases(values in proptest::collection::vec(1u64..1000, 1..20), at in any::<prop::sample::Index>(), delta in 1u64..10, up in any::<bool>()) {
        let before: Table = values.iter().enumerate().map(|(index, value)| (("s".to_owned(), format!("n{index}")), *value)).collect();
        prop_assert_eq!(compare(&before, &before, &Table::new(), None, Increase::Refused), Comparison::default());
        let mut changed = before.clone();
        let key = changed.keys().nth(at.index(changed.len())).cloned().unwrap();
        let value = changed.get_mut(&key).unwrap();
        *value = if up { value.saturating_add(delta) } else { value.saturating_sub(delta.min(*value)) };
        let grew = up;
        let shrank = !up && changed != before;
        let out = compare(&before, &changed, &Table::new(), None, Increase::Refused);
        prop_assert_eq!(out.failures.len(), usize::from(grew));
        prop_assert_eq!(out.notes.len(), usize::from(shrank));
    }
}

#[test]
fn every_crossing_has_its_own_row() {
    let rows = Crossings::default().rows();
    let mut names: Vec<&str> = rows.iter().map(|(name, _)| *name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), rows.len());
    assert!(rows.iter().all(|(name, value)| name.starts_with("host.") && *value == 0));
}

#[test]
fn every_scenario_has_a_distinct_name() {
    let mut names: Vec<&str> = SCENARIOS.iter().map(|scenario| scenario.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), SCENARIOS.len());
    assert!(find("no.such").is_none());
    for scenario in SCENARIOS {
        assert_eq!(find(scenario.name).map(|found| found.name), Some(scenario.name));
    }
}

/// シナリオを SHARDS 組に分けて走らせる (一本のテストが CI の時間上限を越えない)。
/// `skip(shard).step_by(SHARDS)` なので、シナリオを足しても全てがどれかの組に入る。組を増やすときは試験の関数も足す。
const SHARDS: usize = 6;

#[test]
fn the_scenarios_of_shard_0_exit() {
    scenarios_of_shard_exit(0);
}

#[test]
fn the_scenarios_of_shard_1_exit() {
    scenarios_of_shard_exit(1);
}

#[test]
fn the_scenarios_of_shard_2_exit() {
    scenarios_of_shard_exit(2);
}

#[test]
fn the_scenarios_of_shard_3_exit() {
    scenarios_of_shard_exit(3);
}

#[test]
fn the_scenarios_of_shard_4_exit() {
    scenarios_of_shard_exit(4);
}

#[test]
fn the_scenarios_of_shard_5_exit() {
    scenarios_of_shard_exit(5);
}

fn scenarios_of_shard_exit(shard: usize) {
    for &scenario in SCENARIOS.iter().skip(shard).step_by(SHARDS) {
        let plain = plain_run(scenario).unwrap();
        let mut counts = Table::new();
        add_plain(&mut counts, scenario.name, &plain).unwrap();
        let recorded = recorded_run(scenario).unwrap();
        add_profile(&mut counts, scenario.name, &recorded);
        assert!(counts.get(&(scenario.name.to_owned(), "steps".to_owned())).is_some_and(|steps| *steps > 0), "{}", scenario.name);
    }
}

/// 同じシナリオを二度測ると、確保とホストの境界と翻訳を含めて全ての数が同じ (ゲートが決まった値を照らす)。
/// 数えるホストは実行を変えない。記録器で測っても実行は同じ。
#[test]
fn the_counts_of_a_scenario_are_the_same_every_time() {
    for name in ["headless.optimizing", "headless.optimizing.chunk16", "compute.baseline", "audio.optimizing"] {
        let scenario = find(name).unwrap();
        let first = plain_run(scenario).unwrap();
        let second = plain_run(scenario).unwrap();
        assert_eq!(first.outcome, second.outcome, "{name}");
        assert_eq!(first.stats, second.stats, "{name}");
        assert_eq!(first.crossings, second.crossings, "{name}");
        let (mut a, mut b) = (Table::new(), Table::new());
        add_profile(&mut a, name, &recorded_run(scenario).unwrap());
        add_profile(&mut b, name, &recorded_run(scenario).unwrap());
        assert_eq!(a, b, "{name}");
    }
}

/// 数えるホストで包んでも、実行の結果とホストから見えた全ては包まないときと同じ。
#[test]
fn a_tallied_host_runs_the_same_as_the_bare_host() {
    use sake_host_fake::{Behavior, FakeHost};
    use sake::run::{Options, Program, Reference};
    use sake_windows::run_program;
    let make = || {
        let mut host = FakeHost::new(Behavior { chunk: Some(16), ..Behavior::default() });
        host.add_file("data.txt", sake_testkit::HEADLESS_DATA);
        host
    };
    let mut bare = make();
    let mut tallied = crate::tally::Tally::new(make());
    let a = run_program(&mut bare, &mut Reference, Program::from(sake_testkit::HEADLESS), Options::default());
    let b = run_program(&mut tallied, &mut Reference, Program::from(sake_testkit::HEADLESS), Options::default());
    assert_eq!(a, b);
    assert_eq!(bare.seen(), tallied.inner.seen());
    let c = tallied.crossings;
    assert!(c.submit > 0 && c.poll >= c.submit && c.console > 0 && c.console_bytes > 0 && c.begin == 1, "{c:?}");
}

/// 全ての契約を守る表: 契約の使う全てのシナリオに、契約が見る全ての数を同じ値で置き、ファイルを書く繰り返しだけは
/// 一回ごとに 16 バイトずつ書いた形にする。実際に測った数が契約を守ることは `sake-bench` (CI の bench) が確かめる。
fn clean() -> Table {
    use crate::contracts::{CONTRACTS, phase_calls};
    use sake_meter::Phase;
    let names: Vec<String> = ["steps", "allocs", "alloc_bytes", "jit.calls", "jit.deduped", "host.now", "host.write_bytes", "jit.translated", "jit.invalidated", "jit.flushes", "jit.optimized", "jit.interpreted", "fallback.cold", "fallback.unplaced", "fallback.inside", "fallback.short", "experience.peak.handles", "experience.peak.objects", "experience.peak.timers", "experience.peak.ios", "experience.peak.backings", "experience.peak.guest_bytes"]
        .iter()
        .map(|name| (*name).to_owned())
        .chain([Phase::Lift, Phase::Simplify, Phase::Dedupe].map(phase_calls))
        .collect();
    let mut out = Table::new();
    for contract in CONTRACTS {
        for scenario in contract.scenarios {
            for name in &names {
                let value = if name == "jit.deduped" { 0 } else { 100 };
                out.insert(((*scenario).to_owned(), name.clone()), value);
            }
        }
    }
    let calls = i64::from(crate::synth::CALLS);
    crate::contracts::nudge(&mut out, "writeloop.2x.optimizing", "host.write_bytes", calls.saturating_mul(16));
    for (scenario, per) in [("allocloop", 0), ("writeloop", 2), ("rewriteloop", 1), ("readloop", 1), ("blitloop", 0), ("openloop", 0), ("moduleloop", 2), ("findloop", 17), ("d3d9loop", 0), ("ddrawloop", 0), ("dsoundloop", 0), ("wndprocloop", 0), ("dibloop", 0), ("waveoutloop", 0), ("d3d11loop", 45), ("glloop", 4), ("d3d8loop", 11)] {
        crate::contracts::nudge(&mut out, &format!("{scenario}.2x.optimizing"), "allocs", calls.saturating_mul(per));
    }
    out
}

#[test]
fn a_clean_table_keeps_every_contract() {
    let verdicts = crate::contracts::evaluate(&clean());
    assert_eq!(verdicts.len(), crate::contracts::CONTRACTS.len(), "表に無いシナリオを使う契約がある");
    for verdict in verdicts {
        assert!(verdict.holds(), "{}", verdict.json());
    }
}

#[test]
fn every_contract_detects_each_of_its_breakages() {
    let clean = clean();
    for contract in crate::contracts::CONTRACTS {
        assert!(!contract.breaks.is_empty(), "{}/{}: 壊し方が無い", contract.rule, contract.case);
        for (at, breakage) in contract.breaks.iter().enumerate() {
            let mut broken = clean.clone();
            breakage(&mut broken);
            assert_ne!(broken, clean, "{}/{} の壊し方 {at} が何も変えていない", contract.rule, contract.case);
            let verdict = crate::contracts::Verdict { contract, checks: (contract.check)(&broken) };
            assert!(!verdict.holds(), "{}/{} が壊し方 {at} を検出しなかった", contract.rule, contract.case);
        }
    }
}

#[test]
fn every_contract_names_measured_scenarios() {
    for contract in crate::contracts::CONTRACTS {
        for scenario in contract.scenarios {
            assert!(find(scenario).is_some(), "{}/{}: 知らないシナリオ {scenario}", contract.rule, contract.case);
        }
    }
}

#[test]
fn a_broken_contract_reports_one_json_line() {
    let mut broken = clean();
    crate::contracts::nudge(&mut broken, "apiloop.2x.optimizing", "allocs", 128);
    let verdicts = crate::contracts::evaluate(&broken);
    let verdict = verdicts.iter().find(|verdict| !verdict.holds()).unwrap();
    let json = verdict.json();
    assert!(!json.contains('\n'));
    assert!(json.starts_with("{\"rule\":\"steady-state\",\"case\":\"state-api-loop\",\"result\":\"contract_violation\""), "{json}");
    assert!(json.contains("\"observed\":{\"allocs (一回ごとの差)\":128}"), "{json}");
    assert!(json.contains("\"expected\":{\"allocs (一回ごとの差)\":\"== 0\"}"), "{json}");
    assert!(json.contains("\"reproduce\":\"target/release/sake-bench --no-instructions --only apiloop.1x.optimizing && "), "{json}");
    // 期待の書き方と、文字列の逃がし方。
    assert_eq!(crate::contracts::Expect::AtMost(3).text(), "<= 3");
    assert_eq!(crate::contracts::Expect::Equal(-1).text(), "== -1");
    let mut odd = crate::contracts::CONTRACTS[0];
    odd.case = "a\"b\\c\nd";
    let quoted = crate::contracts::Verdict { contract: odd, checks: Vec::new() }.json();
    assert!(quoted.contains("\"case\":\"a\\\"b\\\\c\\u000ad\""), "{quoted}");
}

#[test]
fn a_broken_allocation_contract_names_its_loops() {
    let mut table = clean();
    crate::contracts::nudge(&mut table, "writeloop.2x.optimizing", "allocs", 64);
    let named: Vec<_> = crate::contracts::evaluate(&table).iter().flat_map(crate::contracts::allocation_scenarios).collect();
    assert_eq!(named, [("writeloop.1x.optimizing", "writeloop.2x.optimizing")]);
}

#[test]
fn the_grown_sites_are_listed_most_first() {
    let dhat = |a: u64, b: u64| format!(r#"{{"ftbl":["0x1: malloc (in x)","0x2: sake::write (in x)","0x3: sake::open (in x)"],"pps":[{{"tbk":{a},"fs":[0,1]}},{{"tbk":{b},"fs":[0,2]}}]}}"#);
    let once = crate::sites::sites(&dhat(1, 1)).unwrap();
    let twice = crate::sites::sites(&dhat(3, 9)).unwrap();
    assert_eq!(crate::sites::compare(&once, &twice), "  +8 sake::open\n  +2 sake::write\n");
    assert_eq!(crate::sites::compare(&twice, &once), "");
    assert!(crate::sites::sites("{}").is_err() && crate::sites::sites("no").is_err());
}
