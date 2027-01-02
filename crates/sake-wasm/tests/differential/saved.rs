//! 保存した翻訳 ([`WideTranslator::keep`]) を読んだ統括は、同じ命令を訳し直さず、どの命令でも参照実行器と同じに動く。

use proptest::prelude::*;
use sake_harness::Rng;
use sake_harness::wide::CODE;
use sake_ssa::x64::X64;
use sake_wasm::dispatch::Limits;
use sake_wasm::wide::dispatch::{Build, Refused};

use super::wide_pair::{Jit, Pair, Subject, jit, memory};
use super::wide_run::blocks;

const BUILD: Build = Build([7; 32]);
/// MXCSR の不正確の印 (PE)。
const INEXACT: u16 = 1 << 5;
/// 照合する種の数。
const CASES: u32 = 200;
/// 不正確の印が立って見送る種の数の上限。見送るのは 10 個に 8 個ほどで、proptest の既定の 1024 では 200 個が揃う前に尽きることがある。
const REJECTS: u32 = CASES * 16;

/// 種 `seed` のプログラムと入口の状態を、統括 `jit` で二回走らせ、参照実行器と照合する。
fn run(jit: Jit<X64>, seed: u64) -> Pair<X64> {
    let mut rng = Rng::new(seed);
    let code = blocks(&mut rng);
    let bytes = memory::<X64>(&mut rng, &code);
    let cpu = <X64 as Subject>::entry(&mut rng);
    let mut pair = Pair::<X64>::new(jit, &bytes, cpu, false, true);
    pair.run(&format!("種 {seed}"), None, 60);
    pair.run(&format!("種 {seed} の続き"), None, 60);
    pair
}

fn saved(seed: u64) -> Vec<u8> {
    run(jit(0, Limits::DEFAULT), seed).jit.keep(BUILD)
}

proptest! {
    #![proptest_config(ProptestConfig { max_global_rejects: REJECTS, ..ProptestConfig::with_cases(CASES) })]

    #[test]
    fn saved_blocks_are_not_translated_again(seed in any::<u64>()) {
        let first = run(jit(0, Limits::DEFAULT), seed);
        // 不正確の印は一度立つと残るので、終わりに立っていなければ、立っていると仮定した形は作っていない (その形は保存しない)。
        prop_assume!(first.cpu.mxcsr.bits() & INEXACT == 0);
        let mut first = first;
        let mut next = jit(0, Limits::DEFAULT);
        prop_assert_eq!(next.recall(BUILD, &first.jit.keep(BUILD)), Ok(()));
        prop_assert_eq!(run(next, seed).jit.stats().translated, 0);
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

/// 保存を照合できる種 (終わりに不正確の印が立たない種) が 8 個に 1 個より少なくなると、上の試験は見送りの上限に近づく。
/// 生成する命令列が変わってそうなったら、種しだいではなくここで必ず落とす。
#[test]
fn enough_seeds_end_without_the_inexact_flag() {
    let kept = (0..200).filter(|&seed| run(jit(0, Limits::DEFAULT), seed).cpu.mxcsr.bits() & INEXACT == 0).count();
    assert!(kept >= 25, "{kept}/200");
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
