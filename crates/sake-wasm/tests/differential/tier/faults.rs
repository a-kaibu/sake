//! 途中で失敗して抜ける試験。

use sake_cpu::Reg;
use crate::harness::DATA;
use super::{KEEPS_EBX, accesses, loop_matches, ram_matches, tier_module};

/// 周を繰り返した後、EFLAGS を変えない命令 (`nop`) の後の読み出しが外れる (`nop; mov ebx, [edi];
/// add edi, 0x100; dec ecx; jnz 先頭`)。抜ける statepoint の EFLAGS は周の入口のまま (書き方 Unchanged)
/// だが、周の入口の EFLAGS は前の周の `dec` が作ったもので、記憶の値 (ブロックの入口) より進んでいる。
/// どの実行量でも参照実行器と等しい。
#[test]
pub(super) fn a_fault_after_an_unchanged_statepoint_writes_the_flags_the_loop_made() {
    use sake_cpu::{Cpu, Flags, Reg};
    const CODE: [u8; 13] = [0x90, 0x8B, 0x1F, 0x81, 0xC7, 0x00, 0x01, 0x00, 0x00, 0x49, 0x75, 0xF4, 0xF4];
    for budget in [1u64, 5, 6, 9, 10, 11, 30, 100] {
        let mut start = Cpu::new(crate::harness::CODE);
        start.set_reg(Reg::Ecx, 100);
        start.set_reg(Reg::Edi, 0x6C00);
        start.flags = Flags::from_bits(Flags::CF | Flags::ZF | Flags::OF | Flags::SF);
        let translator = loop_matches(&CODE, start, budget);
        if budget == 100 {
            assert!(translator.stats().optimized_steps > 10, "{:?}", translator.stats());
        }
    }
}

/// 周の中で DF を変え (`std`)、次の周で全ての状態フラグを決める演算 (`add`) の後の読み出しが外れる
/// (`add edi, 0x100; mov ebx, [edi]; std; dec ecx; jnz 先頭`)。`add` の前の EFLAGS は状態フラグの外で周の
/// 入口と等しいが、周の入口の DF は前の周の `std` が立てたもので、記憶の値 (ブロックの入口) と違う。
/// どの実行量でも参照実行器と等しい。
#[test]
pub(super) fn a_fault_after_a_lazy_statepoint_writes_the_flags_the_loop_made() {
    use sake_cpu::{Cpu, Reg};
    const CODE: [u8; 13] = [0x81, 0xC7, 0x00, 0x01, 0x00, 0x00, 0x8B, 0x1F, 0xFD, 0x49, 0x75, 0xF4, 0xF4];
    for budget in [1u64, 5, 6, 9, 10, 11, 30, 100] {
        let mut start = Cpu::new(crate::harness::CODE);
        start.set_reg(Reg::Ecx, 100);
        start.set_reg(Reg::Edi, 0x6B00);
        let translator = loop_matches(&CODE, start, budget);
        if budget == 100 {
            assert!(translator.stats().optimized_steps > 10, "{:?}", translator.stats());
        }
    }
}

/// 整数の読み書き一回ずつを含む命令で、読み出しの失敗、書き込みの失敗、
/// 成功、コードへの書き込みのいずれも、共有された抜け道が参照実行器と同じ状態を返す。
#[test]
pub(super) fn shared_memory_fault_exit_preserves_the_state_before_the_instruction() {
    use sake_cpu::{Cpu, Flags, Reg};
    use sake_cpu::exec::{Exit, run};
    use crate::harness::{CODE, Ram};
    // inc eax; add [edi], eax; jmp $
    let code = [0x40u8, 0x01, 0x07, 0xEB, 0xFE];
    for (address, writable, faults) in [
        (0u32, false, true), (CODE + 0x800, false, true),
        (DATA, false, false), (CODE + 0x800, true, false),
    ] {
        let mut ram = Ram::new(writable);
        ram.bytes[..code.len()].copy_from_slice(&code);
        let mut cpu = Cpu::new(CODE);
        cpu.set_reg(Reg::Eax, 7);
        cpu.set_reg(Reg::Edi, address);
        cpu.flags = Flags::from_bits(Flags::CF | Flags::OF | Flags::ZF);
        let (mut reference_cpu, mut reference_ram) = (cpu, ram.clone());
        let reference = run(&mut reference_cpu, &mut reference_ram, None, 8);
        assert_eq!(matches!(reference.exit, Exit::Fault(_)), faults);
        assert_eq!(reference.steps, if faults { 1 } else { 8 });
        let translator = ram_matches(&ram, cpu, 8);
        assert!(translator.stats().optimized_steps > 0, "{:?}", translator.stats());
    }
}

/// An effectful acyclic block computes a terminal expression after the load;
/// a load fault must still return the preceding statepoint, and a short
/// budget must not perform the load or commit a later register value.
#[test]
pub(super) fn terminal_inline_survives_memory_fault_and_budget() {
    use crate::harness::{CODE, Ram};
    // lea esi,[ecx+8]; mov edx,[ebx]; lea eax,[ecx+4]; jmp +0
    let code = [0x8D, 0x71, 8, 0x8B, 0x13, 0x8D, 0x41, 4, 0xEB, 0];
    let mut ram = Ram::new(false);
    ram.bytes[..code.len()].copy_from_slice(&code);
    for address in [0, DATA] {
        let mut cpu = sake_cpu::Cpu::new(CODE);
        cpu.set_reg(Reg::Eax, 99);
        cpu.set_reg(Reg::Ecx, u32::MAX - 3);
        cpu.set_reg(Reg::Ebx, address);
        for budget in 1..=4 {
            ram_matches(&ram, cpu, budget);
        }
    }
}

/// 周を繰り返さないブロック (`cmp eax, ecx; jb`、`mov eax, ebx; jmp`) は、値を使うレジスタだけを入口で
/// 読み、他のレジスタは読まず、変えないレジスタは書かない。周を繰り返すブロック (`nop; inc eax; dec ecx; jnz 先頭`) は、変える
/// レジスタ (EAX・ECX) を読み、入口の値のまま残るレジスタは読まない。
#[test]
pub(super) fn only_the_registers_a_block_uses_are_read_at_entry() {
    use sake_cpu::Reg;
    let slot = |reg: Reg| sake_wasm::abi::REGS.wrapping_add(reg.number().wrapping_mul(4));
    // `mov eax, ebx; jmp`: EAX は書くが読まない (周を繰り返さないので、入口で抜けるとき記憶の EAX は入口の値)。
    for (code, used) in [(&[0x39u8, 0xC8, 0x72, 0x10][..], &[Reg::Eax, Reg::Ecx][..]), (&KEEPS_EBX[..], &[Reg::Eax, Reg::Ecx][..]), (&[0x89, 0xD8, 0xEB, 0x10][..], &[Reg::Ebx][..])] {
        let wasm = tier_module(code);
        for reg in Reg::ALL {
            let expected = usize::from(used.contains(&reg));
            assert_eq!(accesses(&wasm, slot(reg)).0, expected, "{code:x?} {reg:?}");
            if !used.contains(&reg) && reg != Reg::Eax {
                assert_eq!(accesses(&wasm, slot(reg)).1, 0, "{code:x?} {reg:?}");
            }
        }
    }
}
