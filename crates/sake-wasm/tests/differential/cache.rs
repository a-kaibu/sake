//! コードキャッシュの同一性と寿命: 同じ統括を別のメモリに使う、境界を変える、同じ実体を別の
//! アドレスから書き換える、何度も翻訳し直す。どれも参照実行器と同じに動き、実行器が持つ module は
//! 上限を超えない。

use proptest::prelude::*;
use sake_cpu::exec::{Bus, Exit, Gate, run};
use sake_cpu::{Cpu, Reg};
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Engine, Limits, Translator};

use super::harness::{ALIAS, CODE, DATA, Jit, Ram, Wasmi};

fn jit(limits: Limits) -> Jit {
    Translator::new(Wasmi::new().unwrap(), TargetProfile::BASELINE, limits)
}

/// `code` を CODE に置いたメモリと、ESP がデータの領域を指す CPU。
fn program(code: &[u8], space: u64) -> (Ram, Cpu) {
    let mut ram = Ram::new(true);
    ram.space = space;
    ram.store(CODE, code).unwrap();
    let mut cpu = Cpu::new(CODE);
    cpu.set_reg(Reg::Esp, DATA.checked_add(0x1000).unwrap());
    (ram, cpu)
}

/// 参照実行器と統括で `ram` の上を `cpu` から実行し、同じであることを確かめる。
fn same(translator: &mut Jit, ram: &Ram, cpu: Cpu, gate: Option<Gate>) -> Cpu {
    let (mut expected_cpu, mut expected_ram) = (cpu, ram.clone());
    let expected = run(&mut expected_cpu, &mut expected_ram, gate, 100);
    let (mut got_cpu, mut got_ram) = (cpu, ram.clone());
    let got = translator.run(&mut got_cpu, &mut got_ram, gate, 100).unwrap();
    assert_eq!((got, got_cpu), (expected, expected_cpu));
    assert_eq!(got_ram, expected_ram);
    got_cpu
}

/// 同じアドレス・同じ世代の二つのメモリに同じ統括を使っても、二つ目のメモリの命令を実行する。
#[test]
fn another_memory_with_the_same_generations_is_translated_again() {
    let mut translator = jit(Limits::DEFAULT);
    let (first, cpu) = program(&[0x40, 0xF4], 1);
    assert_eq!(same(&mut translator, &first, cpu, None).reg(Reg::Eax), 1);
    let (second, cpu) = program(&[0x48, 0xF4], 2);
    assert_eq!(first.generation_of(CODE), second.generation_of(CODE));
    assert_eq!(same(&mut translator, &second, cpu, None).reg(Reg::Eax), 0xFFFF_FFFF);
}

/// 翻訳したブロックの途中に境界を置くと、統括は参照実行器と同じ所で止まる。
#[test]
fn a_new_gate_inside_a_translated_block_is_respected() {
    // INC EAX ×3、HLT。
    let mut translator = jit(Limits::DEFAULT);
    let (ram, cpu) = program(&[0x40, 0x40, 0x40, 0xF4], 1);
    same(&mut translator, &ram, cpu, None);
    let gate = Gate { first: CODE.wrapping_add(2), last: CODE.wrapping_add(2) };
    let stopped = same(&mut translator, &ram, cpu, Some(gate));
    assert_eq!(stopped.eip, CODE.wrapping_add(2));
    assert_eq!(stopped.reg(Reg::Eax), 2);
}

/// 同じ実体の別名から、実行中のブロックの次の命令を書き換えると、書き換えた後の命令を実行する。
#[test]
fn a_write_through_an_alias_rewrites_the_running_block() {
    // mov byte [ALIAS+7], 0x40 (7 バイト) で、CODE+7 の NOP を INC EAX にする。HLT。
    let at = ALIAS.wrapping_add(7).to_le_bytes();
    let code = [0xC6, 0x05, at[0], at[1], at[2], at[3], 0x40, 0x90, 0xF4];
    let (mut ram, cpu) = program(&code, 1);
    ram.alias = true;
    let mut translator = jit(Limits::DEFAULT);
    let done = same(&mut translator, &ram, cpu, None);
    assert_eq!(done.reg(Reg::Eax), 1);
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 16, ..ProptestConfig::default() })]

    /// 自分の命令を書き換えて何度も翻訳し直しても、実行器が持つ module のバイト数は上限を超えない。
    #[test]
    fn retranslating_many_times_keeps_the_held_code_within_the_limit(rounds in 50u32..400, bytes in 2_000usize..20_000) {
        let limits = Limits { blocks: 4, bytes };
        let mut translator = jit(limits);
        let (mut ram, cpu) = program(&[0x40, 0xF4], 1);
        for round in 0..rounds {
            let op = if round % 2 == 0 { 0x40 } else { 0x48 };
            ram.store(CODE, &[op]).unwrap();
            let mut got = cpu;
            let ran = translator.run(&mut got, &mut ram, None, 10).unwrap();
            prop_assert!(matches!(ran.exit, Exit::Trap(_)), "{ran:?}");
            prop_assert!(<Wasmi as Engine<Ram>>::held(translator.engine()) <= bytes, "{} > {bytes}", <Wasmi as Engine<Ram>>::held(translator.engine()));
        }
    }
}
