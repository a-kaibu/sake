//! 書き換えとコードキャッシュ: 自分の命令を書き換えるプログラム、実行の合間のホストの書き込み、
//! 上限の小さなコードキャッシュでも、参照実行器と同じに動く。

use proptest::prelude::*;
use sake_cpu::exec::{Bus, Exit, run};
use sake_cpu::inst::Trap;
use sake_cpu::{Cpu, Reg};
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Limits, Translator};

use super::harness::{CODE, DATA, Jit, Ram, Wasmi, case, compare, compare_case};

fn jit(limits: Limits) -> Jit {
    Translator::new(Wasmi::new().unwrap(), TargetProfile::BASELINE, limits)
}

/// コードの領域へ書ける、`code` を CODE に置いたメモリと、ESP がデータの領域を指す CPU。
fn program(code: &[u8]) -> (Ram, Cpu) {
    let mut ram = Ram::new(true);
    ram.store(CODE, code).unwrap();
    let mut cpu = Cpu::new(CODE);
    cpu.set_reg(Reg::Esp, DATA.checked_add(0x1000).unwrap());
    (ram, cpu)
}

/// `mov byte [CODE+7], 0x40` (7 バイト) の次の NOP を INC EAX に書き換え、HLT で止まる。
const REWRITES_NEXT: [u8; 9] = [0xC6, 0x05, 0x07, 0x10, 0x00, 0x00, 0x40, 0x90, 0xF4];

#[test]
fn a_block_that_rewrites_its_own_next_instruction_runs_the_new_instruction() {
    let (ram, cpu) = program(&REWRITES_NEXT);
    let (mut expected_cpu, mut expected_ram) = (cpu, ram.clone());
    let expected = run(&mut expected_cpu, &mut expected_ram, None, 100);
    assert_eq!(expected.exit, Exit::Trap(Trap::Privileged));
    assert_eq!(expected_cpu.reg(Reg::Eax), 1);
    let mut translator = jit(Limits::DEFAULT);
    let (mut got_cpu, mut got_ram) = (cpu, ram);
    let got = translator.run(&mut got_cpu, &mut got_ram, None, 100).unwrap();
    assert_eq!((got, got_cpu), (expected, expected_cpu));
    assert_eq!(got_ram, expected_ram);
    // 書き換えた所で返り、書き換えた後のバイトから翻訳し直した。
    assert!(translator.stats().translated >= 2, "{:?}", translator.stats());
}

#[test]
fn a_repeated_store_that_rewrites_its_own_instruction_stops_repeating_it() {
    // REP STOSB の最初の回が自分の REP の接頭辞を NOP に書き換える。参照実行器は次の回の前に
    // 命令を読み直すので、その後は NOP と一回きりの STOSB になる。
    let (ram, mut cpu) = program(&[0xF3, 0xAA, 0x90, 0xF4]);
    cpu.set_reg(Reg::Edi, CODE);
    cpu.set_reg(Reg::Ecx, 3);
    cpu.set_reg(Reg::Eax, 0x90);
    let (mut expected_cpu, mut expected_ram) = (cpu, ram.clone());
    let expected = run(&mut expected_cpu, &mut expected_ram, None, 100);
    let mut translator = jit(Limits::DEFAULT);
    let (mut got_cpu, mut got_ram) = (cpu, ram);
    let got = translator.run(&mut got_cpu, &mut got_ram, None, 100).unwrap();
    assert_eq!((got, got_cpu), (expected, expected_cpu));
    assert_eq!(got_ram, expected_ram);
    assert_eq!(expected_cpu.reg(Reg::Ecx), 2, "{expected:?} {expected_cpu:?}");
}

#[test]
fn a_host_write_between_runs_retranslates_the_block() {
    // INC EAX、HLT。一度走らせてから、ホストが INC を DEC に書き換える。
    let (mut ram, cpu) = program(&[0x40, 0xF4]);
    let mut translator = jit(Limits::DEFAULT);
    let mut first = cpu;
    translator.run(&mut first, &mut ram, None, 100).unwrap();
    assert_eq!(first.reg(Reg::Eax), 1);
    ram.store(CODE, &[0x48]).unwrap();
    let (mut expected_cpu, mut expected_ram) = (cpu, ram.clone());
    let expected = run(&mut expected_cpu, &mut expected_ram, None, 100);
    let mut got_cpu = cpu;
    let got = translator.run(&mut got_cpu, &mut ram, None, 100).unwrap();
    assert_eq!((got, got_cpu), (expected, expected_cpu));
    assert_eq!(got_cpu.reg(Reg::Eax), 0xFFFF_FFFF);
    assert_eq!(translator.stats().invalidated, 1);
}

#[test]
fn rewriting_programs_reach_the_invalidation() {
    // 無作為な書き換えるプログラムが、実際にブロックを捨てる場合を含む (性質試験が空でない)。
    let mut invalidated = 0u64;
    for seed in 0..400 {
        let mut translator = jit(Limits::DEFAULT);
        compare(seed, 32, true, &mut translator).unwrap();
        invalidated = invalidated.checked_add(translator.stats().invalidated).unwrap();
    }
    assert!(invalidated > 0);
}

#[test]
fn a_full_cache_is_emptied_and_a_block_larger_than_the_cache_is_interpreted() {
    let mut flushes = 0u64;
    for seed in 0..200 {
        let mut translator = jit(Limits { blocks: 1, bytes: Limits::DEFAULT.bytes });
        compare(seed, 32, false, &mut translator).unwrap();
        assert!(translator.blocks() <= 1);
        flushes = flushes.checked_add(translator.stats().flushes).unwrap();
    }
    assert!(flushes > 0);
    for seed in 0..50 {
        let mut translator = jit(Limits { blocks: 8, bytes: 1 });
        compare(seed, 32, false, &mut translator).unwrap();
        assert_eq!((translator.blocks(), translator.stats().compiled), (0, 0));
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

    /// 自分の命令を書き換えるプログラムでも、参照実行器と等しい。
    #[test]
    fn programs_that_rewrite_their_own_code_run_the_same_as_the_reference(seed in any::<u64>(), count in 1usize..48) {
        let mut translator = jit(Limits::DEFAULT);
        prop_assert_eq!(compare(seed, count, true, &mut translator), Ok(()));
    }

    /// どんな上限のコードキャッシュでも、参照実行器と等しく、上限を超えない。
    #[test]
    fn any_cache_limits_run_the_same_as_the_reference(seed in any::<u64>(), count in 1usize..48, blocks in 0usize..4, bytes in 1usize..40_000, rewrite in any::<bool>()) {
        let limits = Limits { blocks, bytes };
        let mut translator = jit(limits);
        prop_assert_eq!(compare_case(seed, case(seed, count, rewrite), &mut translator), Ok(()));
        prop_assert!(translator.blocks() <= blocks && translator.bytes() <= bytes);
    }
}
