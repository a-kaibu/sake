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
    Translator::new(Wasmi::new().unwrap(), TargetProfile { block_limit: sake_cpu::exec::BlockLimit::MAX, tiering: sake_wasm::Tiering::After(2), translate_after: after, batch_after: after }, Limits::DEFAULT)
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

/// 参照実行器へ落ちた理由は一つずつ数える: `add` は理由の欄だけを一つ増やし、冷たい入口で落ちるのは
/// 冷たい入口を数えるとき (`translate_after` > 0) だけで、参照実行器が命令を実行したなら落ちた回数もある。
#[test]
fn fallbacks_count_each_reason_once() {
    use sake_meter::jit::{Fallback, Fallbacks};
    for (why, expected) in [
        (Fallback::Cold, Fallbacks { cold: 1, ..Fallbacks::default() }),
        (Fallback::Unplaced, Fallbacks { unplaced: 1, ..Fallbacks::default() }),
        (Fallback::Inside, Fallbacks { inside: 1, ..Fallbacks::default() }),
        (Fallback::Short, Fallbacks { short: 1, ..Fallbacks::default() }),
    ] {
        let mut fallbacks = Fallbacks::default();
        fallbacks.add(why);
        assert_eq!(fallbacks, expected, "{why:?}");
    }
    let mut full = Fallbacks { cold: u64::MAX, ..Fallbacks::default() };
    full.add(Fallback::Cold);
    assert_eq!(full.cold, u64::MAX);
    for seed in 0..200u64 {
        let after = u32::try_from(seed % 3).unwrap();
        let count = 1usize.wrapping_add(usize::try_from(seed % 40).unwrap());
        let stats = repeated(seed, count, false, after).unwrap().stats();
        let f = stats.fallbacks;
        assert_eq!(f.cold > 0, after > 0, "{seed}: {stats:?}");
        let fell = f.cold.wrapping_add(f.unplaced).wrapping_add(f.inside).wrapping_add(f.short);
        // 落ちた最初の命令で止まる (fault) と、落ちても参照実行器の命令は数えない。
        assert!(stats.interpreted == 0 || fell > 0, "{seed}: {stats:?}");
    }
}

/// `mov ecx, loops; head: inc eax; inc eax; dec ecx; jnz head; hlt` を CODE に置き、製品の形
/// ([`TargetProfile::OPTIMIZING`]) の統括で、メモリ `spaces` の順に一度ずつ参照実行器と比べて走らせる。
/// 製品の形の冷たい回数と、走らせた後の数を返す。
fn product_loop(loops: impl Fn(u32) -> u8, spaces: &[u64]) -> (u32, sake_meter::jit::Stats) {
    let runs = TargetProfile::OPTIMIZING.translate_after;
    assert!(runs > 1, "{runs}");
    let mut translator = Translator::new(Wasmi::new().unwrap(), TargetProfile::OPTIMIZING, Limits::DEFAULT);
    for &space in spaces {
        let (mut ram, cpu) = super::harness::program(&[0xB9, loops(runs), 0, 0, 0, 0x40, 0x40, 0x49, 0x75, 0xFB, 0xF4]);
        ram.space = space;
        super::harness::same_for(&mut translator, &ram, cpu, None, 1000);
    }
    (runs, translator.stats())
}

/// 製品の形では、冷たい入口は翻訳と同じ区切り (制御を移す命令) まで参照実行器で走り、入口ごとに数える。
/// CODE の入口 (一周目を含む) で一回、ループの頭で translate_after 回、HLT の入口で一回だけ参照実行器へ落ち、
/// 翻訳するのはループの頭の一つだけ。
#[test]
fn a_loop_head_is_one_cold_entry_until_it_is_translated() {
    let (runs, stats) = product_loop(|_| 20, &[1]);
    assert_eq!((stats.fallbacks.cold, stats.translated), (u64::from(runs).wrapping_add(2), 1), "{stats:?}");
}

/// 別のメモリへ移って置き場を空にしたら、冷たい入口の回数も忘れる: ループの頭へ translate_after より少なく
/// 入るプログラムを二つのメモリで一度ずつ走らせても、どちらも参照実行器だけで走り何も翻訳しない。
#[test]
fn another_memory_counts_cold_entries_from_zero() {
    let (runs, stats) = product_loop(|runs| u8::try_from(runs).unwrap().wrapping_sub(1), &[1, 2]);
    // 一つのメモリで、CODE の入口で一回、ループの頭で runs - 2 回、HLT の入口で一回。
    assert_eq!((stats.fallbacks.cold, stats.translated), (u64::from(runs).wrapping_mul(2), 0), "{stats:?}");
}
