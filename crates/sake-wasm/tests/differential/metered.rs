//! 計測した実行の差分試験: 計測器 (sake-meter の Recorder) を渡した実行 (`run_metered`) は、渡さない
//! 実行と同じ止まり方・命令の数・CPU・メモリになり、実行した命令を全て一度ずつ計測器に伝え、枠を
//! 全て閉じ、参照実行器・翻訳・持ち上げ・簡約・生成・読み込み・初めての呼び出しの段に名前を付ける。

use proptest::prelude::*;
use sake_meter::Phase;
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
    Translator::new(Wasmi::new().unwrap(), TargetProfile { block_limit: 64, tiering: sake_wasm::Tiering::After(2), translate_after: 1 }, Limits::DEFAULT)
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
    Ok(profile.rows.into_iter().flat_map(|row| row.stack).collect())
}

#[test]
fn a_metered_run_matches_the_unmetered_run_and_reports_every_step() {
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..300u64 {
        let count = 1usize.wrapping_add(usize::try_from(seed % 40).unwrap());
        seen.extend(compare(seed, count, seed % 3 == 0, 5).unwrap());
    }
    for phase in [Phase::Interpret, Phase::Translate, Phase::Lift, Phase::Simplify, Phase::Dedupe, Phase::Emit, Phase::Instantiate, Phase::FirstCall] {
        assert!(seen.iter().any(|name| name.ends_with(phase.name())), "{} の枠が無い: {seen:?}", phase.name());
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 100, ..ProptestConfig::default() })]

    /// 自分を書き換えるプログラムでも、計測した実行は計測しない実行と同じで、命令を全て数える。
    #[test]
    fn any_metered_run_matches_and_counts_every_step(seed in any::<u64>(), count in 1usize..48, rewrite in any::<bool>()) {
        let compared = compare(seed, count, rewrite, 4);
        prop_assert!(compared.is_ok(), "{:?}", compared.err());
    }
}
