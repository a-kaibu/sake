//! 保存した翻訳 ([`WideTranslator::keep`]) を読んだ統括は、同じ命令を訳し直さず、どの命令でも参照実行器と同じに動く。

use proptest::prelude::*;
use sake_cpu::sse::Mxcsr;
use sake_harness::Rng;
use sake_harness::wide::CODE;
use sake_ssa::x64::X64;
use sake_wasm::dispatch::Limits;
use sake_wasm::wide::dispatch::{Build, Refused};
use sake_x64::XmmReg;

use super::wide_pair::{Jit, Pair, Subject, jit, memory};
use super::wide_run::blocks;

const BUILD: Build = Build([7; 32]);
/// MXCSR の不正確の印 (PE)。
const INEXACT: u16 = 1 << 5;
/// 種 `seed` のプログラムと入口の状態を、統括 `jit` で二回走らせ、参照実行器と照合する。
///
/// 入口の不正確の印は下ろす。立った状態から始めると浮動小数点のブロックは保存しない形になり
/// ([`forms_that_assume_the_inexact_flag_are_not_saved`])、乱数の入口の 8 割で再利用を確かめられない。
fn run(jit: Jit<X64>, seed: u64) -> Pair<X64> {
    let mut rng = Rng::new(seed);
    let code = blocks(&mut rng);
    let bytes = memory::<X64>(&mut rng, &code);
    let mut cpu = <X64 as Subject>::entry(&mut rng);
    cpu.mxcsr = Mxcsr::from_bits(cpu.mxcsr.bits() & !INEXACT);
    let mut pair = Pair::<X64>::new(jit, &bytes, cpu, false, true);
    pair.run(&format!("種 {seed}"), None, 60);
    pair.run(&format!("種 {seed} の続き"), None, 60);
    pair
}

fn saved(seed: u64) -> Vec<u8> {
    run(jit(0, Limits::DEFAULT), seed).jit.keep(BUILD)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn saved_blocks_are_not_translated_again(seed in any::<u64>()) {
        let mut first = run(jit(0, Limits::DEFAULT), seed);
        let translated = first.jit.stats().translated;
        let rounded = first.cpu.mxcsr.bits() & INEXACT != 0;
        let mut next = jit(0, Limits::DEFAULT);
        prop_assert_eq!(next.recall(BUILD, &first.jit.keep(BUILD)), Ok(()));
        let again = run(next, seed).jit.stats().translated;
        // 途中で不正確の印が立つと、立っていると仮定した形だけは訳し直す (保存しない)。立たなければ一つも訳し直さない。
        prop_assert!(again <= if rounded { translated } else { 0 }, "{again} > {translated} (rounded {rounded})");
    }

    #[test]
    fn saved_blocks_of_other_code_are_not_run(seed in any::<u64>(), other in any::<u64>()) {
        let mut next = jit(0, Limits::DEFAULT);
        prop_assert_eq!(next.recall(BUILD, &saved(seed)), Ok(()));
        // 同じ番地に違う命令を置く。照合は [`Pair::run`] の中。
        run(next, other);
    }

    #[test]
    fn saved_blocks_of_another_translator_are_refused(seed in any::<u64>(), build in any::<[u8; 32]>(), bytes in proptest::collection::vec(any::<u8>(), 0..200)) {
        prop_assume!(Build(build) != BUILD);
        let stored = saved(seed);
        prop_assert_eq!(jit::<X64>(0, Limits::DEFAULT).recall(Build(build), &stored), Err(Refused::OtherTranslator));
        prop_assert_eq!(jit::<X64>(1, Limits::DEFAULT).recall(BUILD, &stored), Err(Refused::OtherTranslator));
        prop_assert!(jit::<X64>(0, Limits::DEFAULT).recall(BUILD, &bytes).is_err());
    }
}

/// 不正確の印が立っていると仮定した形は保存せず、次の統括が訳し直す。立っていないと仮定した形は保存して訳し直さない。
#[test]
fn forms_that_assume_the_inexact_flag_are_not_saved() {
    // addsd xmm0,xmm1; hlt。1.0 + 1.0 は正確に表せるので、走らせても印は変わらない。
    let program = |mxcsr: u16, jit: Jit<X64>| {
        let bytes = memory::<X64>(&mut Rng::new(1), &[0xF2, 0x0F, 0x58, 0xC1, 0xF4]);
        let mut cpu = sake_x64::Cpu::new(CODE);
        cpu.mxcsr = Mxcsr::from_bits(mxcsr);
        cpu.set_xmm(XmmReg::ALL[0], u128::from(1.0f64.to_bits()));
        cpu.set_xmm(XmmReg::ALL[1], u128::from(1.0f64.to_bits()));
        let mut pair = Pair::<X64>::new(jit, &bytes, cpu, false, true);
        pair.run("一命令", None, 10);
        pair
    };
    for (mxcsr, again) in [(Mxcsr::INIT.bits() | INEXACT, 1), (Mxcsr::INIT.bits(), 0)] {
        let mut first = program(mxcsr, jit(0, Limits::DEFAULT));
        assert_eq!(first.jit.stats().translated, 1, "{mxcsr:#x}");
        let mut next = jit(0, Limits::DEFAULT);
        assert_eq!(next.recall(BUILD, &first.jit.keep(BUILD)), Ok(()));
        assert_eq!(program(mxcsr, next).jit.stats().translated, again, "{mxcsr:#x}");
    }
}

/// 同じ番地の一命令を変えたプログラムは、保存した翻訳を使わない。
#[test]
fn a_changed_instruction_is_translated_again() {
    // mov eax,1; hlt と mov eax,2; hlt
    let program = |value: u8, jit: Jit<X64>| {
        let bytes = memory::<X64>(&mut Rng::new(1), &[0xB8, value, 0, 0, 0, 0xF4]);
        let mut pair = Pair::<X64>::new(jit, &bytes, sake_x64::Cpu::new(CODE), false, true);
        pair.run("一命令", None, 10);
        pair
    };
    let stored = program(1, jit(0, Limits::DEFAULT)).jit.keep(BUILD);
    let mut next = jit(0, Limits::DEFAULT);
    assert_eq!(next.recall(BUILD, &stored), Ok(()));
    let pair = program(2, next);
    assert_eq!((pair.cpu.reg(sake_x64::Reg::Rax), pair.jit.stats().translated), (2, 1));
}
