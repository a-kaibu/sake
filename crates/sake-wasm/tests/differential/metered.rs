//! 計測した実行の差分試験: 計測器 (sake-meter の Recorder) を渡した実行 (`run_metered`) は、渡さない
//! 実行と同じ止まり方・命令の数・CPU・メモリになり、実行した命令を全て一度ずつ計測器に伝え、枠を
//! 全て閉じ、参照実行器・翻訳・持ち上げ・簡約・生成・読み込み・初めての呼び出しの段に名前を付ける。
//! ブロックの呼び出し (入口と段ごと) の命令の和は、翻訳したコードが実行した命令の数と同じ。

use proptest::prelude::*;
use sake_meter::{BlockExit, Fallback, Frame, Phase};
use sake_meter::recorder::{Clock, NoAllocs, Recorder};
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Limits, Translator};
use sake_wasmi::Wasmi;

use super::harness::{Jit, case};

/// 読むたびに 1 進む時計。
struct Ticks(u64);

impl Clock for Ticks {
    fn now_ns(&mut self) -> u64 {
        self.0 = self.0.saturating_add(1);
        self.0
    }
}

/// 冷たい入口を一度参照実行器で走らせ、二度走ったブロックを最適化の段へ上げる統括 (全ての段に届く)。
fn tiered() -> Jit {
    Translator::new(Wasmi::new().unwrap(), TargetProfile { block_limit: sake_cpu::exec::BlockLimit::MAX, tiering: sake_wasm::Tiering::After(2), translate_after: 1, batch_after: 1 }, Limits::DEFAULT)
}

/// 同じ場合を計測せずと計測して `rounds` 回ずつ走らせ、毎回同じであることと、計測器が数えた命令の数が
/// 実行した命令の数であることを確かめる。計測器の段の名前の集まりを返す。
fn compare(seed: u64, count: usize, rewrite: bool, rounds: usize) -> Result<Vec<String>, String> {
    let (mut plain, mut metered) = (tiered(), tiered());
    let mut recorder = Recorder::new(Ticks(0), NoAllocs, None);
    let mut steps = 0u64;
    for round in 0..rounds {
        let case = case(seed, count, rewrite);
        let (mut cpu, mut ram) = (case.cpu, case.ram.clone());
        let expected = plain.run(&mut cpu, &mut ram, case.gate, case.budget).map_err(|error| format!("種 {seed}: {error:?}"))?;
        let (mut cpu2, mut ram2) = (case.cpu, case.ram);
        let got = metered.run_metered(&mut cpu2, &mut ram2, case.gate, case.budget, &mut recorder).map_err(|error| format!("種 {seed}: {error:?}"))?;
        if (expected, cpu) != (got, cpu2) || ram != ram2 {
            return Err(format!("種 {seed} の {round} 回目: 計測しない {expected:?}、計測した {got:?}、メモリの一致 {}", ram == ram2));
        }
        if recorder.depth() != 0 {
            return Err(format!("種 {seed}: 閉じていない枠が {} 個", recorder.depth()));
        }
        steps = steps.saturating_add(got.steps);
    }
    let profile = recorder.finish();
    if profile.total_steps() != steps || profile.meta.unbalanced != 0 {
        return Err(format!("種 {seed}: 計測器の命令 {}、実行した命令 {steps}、閉じ忘れ {}", profile.total_steps(), profile.meta.unbalanced));
    }
    let block_steps = profile.blocks.iter().fold(0u64, |sum, block| sum.saturating_add(block.steps));
    let block_calls = profile.blocks.iter().fold(0u64, |sum, block| sum.saturating_add(block.calls));
    let exits = profile.blocks.iter().fold(0u64, |sum, block| sum.saturating_add(block.exits.iter().sum::<u64>()));
    let stats = metered.stats();
    if block_steps != stats.compiled || block_calls != stats.calls || exits != block_calls {
        return Err(format!("種 {seed}: ブロックの命令 {block_steps} と呼び出し {block_calls} (理由の和 {exits})、翻訳したコードの命令 {} と呼び出し {}", stats.compiled, stats.calls));
    }
    Ok(profile.rows.into_iter().flat_map(|row| row.stack).collect())
}

#[test]
fn a_metered_run_matches_the_unmetered_run_and_reports_every_step() {
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..120u64 {
        let count = 1usize.wrapping_add(usize::try_from(seed % 40).unwrap());
        seen.extend(compare(seed, count, seed % 3 == 0, 4).unwrap());
    }
    for phase in [Phase::Translate, Phase::Lift, Phase::Simplify, Phase::Dedupe, Phase::Emit, Phase::Instantiate, Phase::FirstCall] {
        assert!(seen.iter().any(|name| name.ends_with(phase.name())), "{} の枠が無い: {seen:?}", phase.name());
    }
    let names = sake_meter::profile::Names::default();
    for why in [Fallback::Cold, Fallback::Unplaced, Fallback::Inside] {
        let label = names.label(Frame::Fallback(why));
        assert!(seen.contains(&label), "{label} の枠が無い: {seen:?}");
    }
}

#[test]
fn every_code_has_its_own_block_exit() {
    use sake_wasm::abi::Code;
    let exits: Vec<BlockExit> = Code::ALL.iter().map(|code| code.exit()).collect();
    assert_eq!(exits, BlockExit::ALL);
    for code in Code::ALL {
        assert_eq!(code.exit().index(), usize::try_from(code.number()).unwrap());
    }
}

/// 数の名前は重ならず、どの欄もちょうど一つの名前で出る (欄ごとに違う値を置いて確かめる)。
#[test]
fn stats_are_named_once_each() {
    use sake_meter::jit::{Fallbacks, Stats};
    let stats = Stats { compiled: 1, interpreted: 2, translated: 3, invalidated: 4, flushes: 5, optimized: 6, optimized_steps: 7, calls: 8, links: 14, deduped: 9, fallbacks: Fallbacks { cold: 10, unplaced: 11, inside: 12, short: 13 } };
    let named = stats.named();
    let names: std::collections::BTreeSet<&str> = named.iter().map(|(name, _)| *name).collect();
    assert_eq!(names.len(), named.len());
    let mut values: Vec<u64> = named.iter().map(|(_, value)| *value).collect();
    values.sort_unstable();
    assert_eq!(values, (1..=14).collect::<Vec<u64>>());
    assert!(named.iter().all(|(name, _)| name.starts_with("jit.") || name.starts_with("fallback.")));
    for why in Fallback::ALL {
        assert!(names.contains(format!("fallback.{}", match why { Fallback::Cold => "cold", Fallback::Unplaced => "unplaced", Fallback::Inside => "inside", Fallback::Short => "short" }).as_str()));
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 40, ..ProptestConfig::default() })]

    /// 自分を書き換えるプログラムでも、計測した実行は計測しない実行と同じで、命令を全て数える。
    #[test]
    fn any_metered_run_matches_and_counts_every_step(seed in any::<u64>(), count in 1usize..48, rewrite in any::<bool>()) {
        let compared = compare(seed, count, rewrite, 4);
        prop_assert!(compared.is_ok(), "{:?}", compared.err());
    }
}
