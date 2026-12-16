//! 単体で作ったブロックを、実行の統括が作ったもの、および参照実行器と照合する。

use sake_cpu::Reg;
use sake_cpu::exec::{Bus, Exit, Gate, run};
use sake_wasm::abi::{Code, Run, Running, Span, Sync, Watch};
use sake_wasm::compiler::{Compiler, Passes};
use sake_wasm::dispatch::{Chain, Engine, PAGE_BITS};

use super::harness::{CODE, DATA, Wasmi, direct, eager, program, same_for};

/// 入力の長さと境界を動かして、値だけでなく作用・statepoint と止まる理由まで比べる。
#[test]
fn byte_input_matches_the_lift_from_memory() {
    use sake_ssa::lift::{lift, lift_bytes};

    let bytes = [0x8B, 0x45, 4, 0x03, 0x45, 4, 0x89, 0x45, 8, 0x75, 0xF5];
    for end in 0..=bytes.len() {
        let prefix = &bytes[..end];
        for offset in 0..=bytes.len() {
            let at = CODE.wrapping_add(u32::try_from(offset).unwrap());
            let gate = Some(Gate { first: at, last: at });
            let mut source = sake_harness::Code { base: CODE, bytes: prefix };
            assert_eq!(lift_bytes(CODE, prefix, gate), lift(&mut source, CODE, gate));
        }
    }
}

/// 最初から最適化する形、走ってから段を上げる形の両方で module と範囲が一致する。
#[test]
fn the_compiler_and_both_runtime_paths_emit_the_same_block() {
    let compiler = Compiler::default();
    for (bytes, simd) in [
        (&[0x01, 0xC8, 0xEB, 0][..], false), // add eax,ecx; jmp +0
        (&[0x0F, 0x58, 0xC1, 0xEB, 0], true), // addps xmm0,xmm1; jmp +0
    ] {
        let compiled = compiler.compile(CODE, bytes, None).unwrap();
        assert_eq!(compiled.block.simd, simd);
        let (ram, mut cpu) = program(bytes);
        cpu.set_reg(Reg::Eax, u32::MAX);
        cpu.set_reg(Reg::Ecx, 1);
        cpu.sse.set_mxcsr(0x1FA0).unwrap();
        for mut translator in [direct(), eager()] {
            for _ in 0..2 {
                same_for(&mut translator, &ram, cpu, None, 2);
            }
            assert_eq!(translator.block(CODE), Some(&compiled.block));
            assert!(translator.stats().optimized_steps >= 2);
        }
    }
}

/// 設定ごとの module 自体を呼ぶ。定数計算・同じ読み出し・書き込みと、読み出しで失敗したときの
/// 途中の状態の両方を確かめる。別の module や参照実行への切り替えはない。
#[test]
fn every_compiler_pass_selection_matches_the_reference() {
    let bytes = [
        0xB8, 1, 0, 0, 0, 0x83, 0xC0, 2, // mov eax,1; add eax,2
        0x8B, 0x4D, 4, 0x8B, 0x55, 4, // mov ecx,[ebp+4]; mov edx,[ebp+4]
        0x01, 0xC8, 0x89, 0x45, 8, 0xEB, 0, // add eax,ecx; mov [ebp+8],eax; jmp +0
    ];
    let (mut ram, mut cpu) = program(&bytes);
    ram.store(DATA + 4, &u32::MAX.to_le_bytes()).unwrap();
    let watch = Watch::new(&[(CODE >> PAGE_BITS, ram.generation_of(CODE))]).unwrap();
    let mut engine = Wasmi::new().unwrap();
    for simplify in [false, true] {
        for dedupe_loads in [false, true] {
            let passes = Passes { simplify, dedupe_loads };
            let block = Compiler::new(passes).compile(CODE, &bytes, None).unwrap().block;
            let module = engine.instantiate(&block.wasm).unwrap();
            let code = Running { span: Span { start: CODE, bytes: block.bytes }, watch };
            for base in [DATA, 0] {
                cpu.set_reg(Reg::Ebp, base);
                let (mut expected, mut memory) = (cpu, ram.clone());
                let reference = run(&mut expected, &mut memory, None, 7);
                let (mut got, mut actual) = (cpu, ram.clone());
                let request = Run { budget: 7, sync: Sync::Integer };
                let called = engine.call(&module, &mut got, &mut actual, request, code, &Chain::default()).unwrap();
                assert_eq!((called.steps, called.optimized_steps), (reference.steps, reference.steps));
                assert_eq!(got, expected, "{passes:?}");
                assert_eq!(actual, memory);
                if base == DATA {
                    assert_eq!(reference.exit, Exit::Budget);
                    assert_eq!(called.code, Code::Next.number());
                } else {
                    let Exit::Fault(fault) = reference.exit else { panic!() };
                    assert_eq!((called.code, called.fault), (Code::Fault.number(), Some(fault)));
                }
            }
            engine.release(module);
        }
    }
}
