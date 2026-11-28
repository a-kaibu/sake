//! 冷たい入口の差分試験: 翻訳する前に参照実行器で入る回数 (`TargetProfile::translate_after`) を変えても、
//! 何度目の実行でも (参照実行器で走る回、baseline で走る回、最適化の段で走る回) 止まり方・命令の数・
//! 状態・メモリが参照実行器と等しい。

use proptest::prelude::*;
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Limits, Translator};
use sake_wasmi::Wasmi;

use super::harness::{Jit, case, compare_case};

/// 冷たい入口を `after` 回だけ参照実行器で走らせ、二回走ったブロックを最適化の段へ上げる統括。
fn cold(after: u32) -> Jit {
    Translator::new(Wasmi::new().unwrap(), TargetProfile { block_limit: 64, tiering: sake_wasm::Tiering::After(2), translate_after: after }, Limits::DEFAULT)
}

/// 同じ場合を、冷たい回・baseline の回・最適化の段の回の全てに届くまで繰り返す。
fn repeated(seed: u64, count: usize, rewrite: bool, after: u32) -> Result<Jit, String> {
    let mut translator = cold(after);
    for _ in 0..after.saturating_add(4) {
        compare_case(seed, case(seed, count, rewrite), &mut translator)?;
    }
    Ok(translator)
}

#[test]
fn every_run_matches_the_reference_from_cold_to_optimized() {
    let (mut interpreted, mut compiled, mut optimized) = (0u64, 0u64, 0u64);
    for seed in 0..1500u64 {
        let after = u32::try_from(seed % 5).unwrap();
        let count = 1usize.wrapping_add(usize::try_from(seed % 40).unwrap());
        let translator = repeated(seed, count, false, after).unwrap();
        let stats = translator.stats();
        interpreted = interpreted.wrapping_add(stats.interpreted);
        compiled = compiled.wrapping_add(stats.compiled);
        optimized = optimized.wrapping_add(stats.optimized_steps);
    }
    // 三つの道のどれも実際に走った。
    assert!(interpreted > 5000 && compiled > 10_000 && optimized > 5000, "参照実行器 {interpreted}、翻訳 {compiled}、最適化の段 {optimized}");
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 200, ..ProptestConfig::default() })]

    /// 自分を書き換えるプログラムでも、冷たい回と翻訳した回が参照実行器と等しい。
    #[test]
    fn rewriting_programs_match_from_cold_to_optimized(seed in any::<u64>(), count in 1usize..48, after in 0u32..5) {
        prop_assert!(repeated(seed, count, true, after).is_ok(), "{:?}", repeated(seed, count, true, after).err());
    }
}
