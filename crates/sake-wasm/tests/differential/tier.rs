//! 最適化の段の差分試験: 一度走ったブロックを最適化の段へ上げ、同じ場合をもう一度走らせて、
//! 止まり方・命令の数・状態・メモリが参照実行器と等しいことを確かめる。

use proptest::prelude::*;
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Limits, Translator};

use super::harness::{Jit, Wasmi, case, compare_case};

/// 一度走ったら最適化の段へ上げる。
fn eager() -> Jit {
    Translator::new(Wasmi::new().unwrap(), TargetProfile { block_limit: 64, tier_up: Some(1) }, Limits::DEFAULT)
}

/// 同じ場合を二度走らせる (二度目は最適化の段のブロックを使う)。
fn twice(seed: u64, count: usize, rewrite: bool, translator: &mut Jit) -> Result<(), String> {
    compare_case(seed, case(seed, count, rewrite), translator)?;
    compare_case(seed, case(seed, count, rewrite), translator)
}

/// 無作為な命令の列 (場合ごとに新しい置き場。同じアドレスに違うコードを置くので) で、最適化の段の
/// ブロックが参照実行器と等しい。
#[test]
fn optimized_blocks_run_the_same_as_the_reference() {
    let (mut optimized, mut steps) = (0u64, 0u64);
    for seed in 0..3000u64 {
        let mut translator = eager();
        let count = 1usize.wrapping_add(usize::try_from(seed % 40).unwrap());
        twice(seed, count, false, &mut translator).unwrap();
        optimized = optimized.wrapping_add(translator.stats().optimized);
        steps = steps.wrapping_add(translator.stats().optimized_steps);
    }
    assert!(optimized > 1000, "最適化の段へ上げたブロックが {optimized} 個");
    assert!(steps > 4000, "最適化の段が実行した命令が {steps} 個");
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

    /// 自分を書き換えるプログラムでも、最適化の段のブロックは参照実行器と等しい。
    #[test]
    fn optimized_blocks_that_rewrite_their_code_run_the_same(seed in any::<u64>(), count in 1usize..48) {
        let mut translator = eager();
        prop_assert_eq!(twice(seed, count, true, &mut translator), Ok(()));
    }
}


/// 自分へ戻る短い繰り返し (`add eax, ecx; dec ecx; jnz 先頭`) は、最適化の段の一度の呼び出しの中で
/// 何周も回り、どの実行量・回数でも参照実行器と等しい。
#[test]
fn a_loop_to_its_own_start_runs_many_rounds_in_one_call() {
    use sake_cpu::exec::run;
    use sake_cpu::{Cpu, Reg};
    let code = [0x01, 0xC8, 0x49, 0x75, 0xFB, 0xF4];
    for (rounds, budget) in [(1u32, 100u64), (2, 100), (1000, 5000), (1000, 2999), (1000, 3000), (1000, 3001), (5000, 7)] {
        let mut ram = super::harness::Ram::new(false);
        ram.bytes[..code.len()].copy_from_slice(&code);
        let mut start = Cpu::new(super::harness::CODE);
        start.set_reg(Reg::Ecx, rounds);
        let mut translator = eager();
        let (mut cpu, mut memory) = (start, ram.clone());
        let expected = run(&mut cpu, &mut memory, None, budget);
        // 一度目で最適化の段へ上がり、二度目はその段で走る。
        for _ in 0..2 {
            let (mut got_cpu, mut got_memory) = (start, ram.clone());
            let got = translator.run(&mut got_cpu, &mut got_memory, None, budget).unwrap();
            assert_eq!((got, got_cpu), (expected, cpu), "{rounds} 周、実行量 {budget}");
            assert!(got_memory == memory);
        }
        let stats = translator.stats();
        if rounds == 1000 && budget >= 3000 {
            assert!(stats.calls < 50, "{rounds} 周で {} 回呼んだ", stats.calls);
        }
    }
}
