//! 命令の種類ごとの差分試験と、無作為な命令の列の差分試験。

use sake_cpu::inst::{SelectorMove, StackOp};
use sake_ordered::BTreeSet;

use proptest::prelude::*;
use sake_cpu::inst::Op;
use sake_wasm::dispatch::Limits;

use super::harness::{Rng, case, compare, instruction, jit};

/// 命令の種類の名前。
fn kind(op: &Op) -> &'static str {
    match op {
        Op::Alu { .. } => "Alu",
        Op::Test { .. } => "Test",
        Op::Mov { .. } => "Mov",
        Op::MovExtend { .. } => "MovExtend",
        Op::Lea { .. } => "Lea",
        Op::Xchg { .. } => "Xchg",
        Op::Unary { .. } => "Unary",
        Op::MulDiv { .. } => "MulDiv",
        Op::Imul { .. } => "Imul",
        Op::Shift { .. } => "Shift",
        Op::DoubleShift { .. } => "DoubleShift",
        Op::Bit { .. } => "Bit",
        Op::BitScan { .. } => "BitScan",
        Op::Bswap { .. } => "Bswap",
        Op::Xadd { .. } => "Xadd",
        Op::Cmpxchg { .. } => "Cmpxchg",
        Op::Cmpxchg8b { .. } => "Cmpxchg8b",
        Op::Setcc { .. } => "Setcc",
        Op::Cmov { .. } => "Cmov",
        Op::Stack(StackOp::Push { .. }) => "Push",
        Op::Stack(StackOp::Pop { .. }) => "Pop",
        Op::Stack(StackOp::Pushad { narrow: false }) => "Pushad",
        Op::Stack(StackOp::Pushad { narrow: true }) => "Pusha",
        Op::Stack(StackOp::Popad { narrow: false }) => "Popad",
        Op::Stack(StackOp::Popad { narrow: true }) => "Popa",
        Op::Stack(StackOp::Pushf { narrow: false }) => "Pushfd",
        Op::Stack(StackOp::Pushf { narrow: true }) => "Pushfw",
        Op::Stack(StackOp::Popf { narrow: false }) => "Popfd",
        Op::Stack(StackOp::Popf { narrow: true }) => "Popfw",
        Op::Lahf => "Lahf",
        Op::Sahf => "Sahf",
        Op::Flag(_) => "Flag",
        Op::Extend { .. } => "Extend",
        Op::SignSplit { .. } => "SignSplit",
        Op::Xlat { .. } => "Xlat",
        Op::Call { .. } => "Call",
        Op::Jmp { .. } => "Jmp",
        Op::Jcc { .. } => "Jcc",
        Op::Loop { .. } => "Loop",
        Op::Ret { .. } => "Ret",
        Op::Leave => "Leave",
        Op::Str { .. } => "Str",
        Op::Nop => "Nop",
        Op::Trap(_) => "Trap",
        Op::Into => "Into",
        Op::X87(_) => "X87",
        Op::Sse(_) => "Sse",
        Op::Mmx(_) => "Mmx",
        Op::Cpuid => "Cpuid",
        Op::Rdtsc => "Rdtsc",
        Op::Selector(SelectorMove::Store { .. }) => "StoreSegment",
        Op::Selector(SelectorMove::Load { .. }) => "LoadSegment",
    }
}

const KINDS: usize = 48;

#[test]
fn the_generator_reaches_every_kind_of_instruction() {
    let mut rng = Rng::new(1);
    let mut seen = BTreeSet::new();
    for _ in 0..200_000 {
        seen.insert(kind(&instruction(&mut rng).1));
        if seen.len() == KINDS {
            return;
        }
    }
    panic!("届かなかった種類がある: {} / {KINDS} ({seen:?})", seen.len());
}

#[test]
fn every_kind_of_instruction_runs_the_same_as_the_reference() {
    // 種ごとに、最初の命令の種類を集めながら、全ての種類が一度は先頭で比べられるまで続ける。
    let mut translator = jit(Limits::DEFAULT);
    let mut seen = BTreeSet::new();
    let mut seed = 0u64;
    while seen.len() < KINDS {
        assert!(seed < 400_000, "先頭に来なかった種類がある: {seen:?}");
        let first = case(seed, 1, false).first;
        if seen.insert(kind(&first)) || seed.is_multiple_of(64) {
            let mut fresh = jit(Limits::DEFAULT);
            compare(seed, 1, false, &mut fresh).unwrap();
        }
        seed += 1;
    }
    compare(seed, 1, false, &mut translator).unwrap();
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

    /// 無作為な命令の列でも、止まり方・命令の数・状態・メモリが参照実行器と等しい。
    #[test]
    fn random_programs_run_the_same_as_the_reference(seed in any::<u64>(), count in 1usize..48) {
        let mut translator = jit(Limits::DEFAULT);
        prop_assert_eq!(compare(seed, count, false, &mut translator), Ok(()));
    }
}
