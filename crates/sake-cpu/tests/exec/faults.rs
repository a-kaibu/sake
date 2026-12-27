//! 失敗した命令と、定義されていない命令の契約。

use sake_cpu::exec::{Access, Cause, Exit, MemFault, step};
use sake_cpu::inst::Trap;
use sake_cpu::alu::DivideError;
use sake_cpu::{Cpu, Reg};
use crate::contract::{BASE, END, READ_ONLY, Ram, fresh};

/// CMPXCHG8B の場所が書けなければ、値が違うときもレジスタとフラグを変えずに失敗する。レジスタの形は定義されていない命令。
#[test]
pub(super) fn a_failing_cmpxchg8b_changes_nothing_and_a_register_form_is_undefined() {
    for (at, cause) in [(READ_ONLY + 8, Cause::Protection), (END + 8, Cause::NotPresent)] {
        let mut ram = Ram::new(&[0x0F, 0xC7, 0x0F]);
        let mut cpu = fresh();
        cpu.set_reg(Reg::Edi, at);
        cpu.set_reg(Reg::Eax, 7);
        let before = cpu;
        assert_eq!(step(&mut cpu, &mut ram), Err(Exit::Fault(MemFault { addr: at, access: Access::Write, cause })));
        assert_eq!(cpu, before);
        assert_eq!(ram.stores, 0);
    }
    let mut ram = Ram::new(&[0x0F, 0xC7, 0xC9]);
    assert_eq!(step(&mut fresh(), &mut ram), Err(Exit::Trap(Trap::InvalidOpcode)));
}

#[test]
pub(super) fn a_faulting_store_changes_nothing() {
    // push eax で、スタックが読み出し専用の領域にある。
    let mut ram = Ram::new(&[0x50]);
    let mut cpu = fresh();
    cpu.set_reg(Reg::Esp, READ_ONLY + 0x10);
    cpu.set_reg(Reg::Eax, 7);
    let before = cpu;
    let exit = step(&mut cpu, &mut ram).unwrap_err();
    assert_eq!(exit, Exit::Fault(MemFault { addr: READ_ONLY + 0xC, access: Access::Write, cause: Cause::Protection }));
    assert_eq!(cpu, before);
    assert_eq!(ram.stores, 0);
}

#[test]
pub(super) fn a_faulting_call_does_not_push_the_return_address() {
    // call [0x0] (読めない場所から飛び先を読む)。
    let mut ram = Ram::new(&[0xFF, 0x15, 0, 0, 0, 0]);
    let mut cpu = fresh();
    let before = cpu;
    let exit = step(&mut cpu, &mut ram).unwrap_err();
    assert!(matches!(exit, Exit::Fault(MemFault { addr: 0, access: Access::Read, .. })), "{exit:?}");
    assert_eq!(cpu, before);
    assert_eq!(ram.stores, 0);
}

#[test]
pub(super) fn division_errors_say_why_and_leave_the_state() {
    // xor ecx, ecx; div ecx
    let mut ram = Ram::new(&[0x31, 0xC9, 0xF7, 0xF1]);
    let mut cpu = fresh();
    step(&mut cpu, &mut ram).unwrap();
    let before = cpu;
    assert_eq!(step(&mut cpu, &mut ram), Err(Exit::Trap(Trap::DivideError(DivideError::ByZero))));
    assert_eq!(cpu, before);
    // mov edx, 2; mov ecx, 1; div ecx: 商が 32 ビットに収まらない。
    let mut ram = Ram::new(&[0xBA, 2, 0, 0, 0, 0xB9, 1, 0, 0, 0, 0xF7, 0xF1]);
    let mut cpu = fresh();
    step(&mut cpu, &mut ram).unwrap();
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!(step(&mut cpu, &mut ram), Err(Exit::Trap(Trap::DivideError(DivideError::Overflow))));
}

#[test]
pub(super) fn unsupported_and_undefined_instructions_are_different() {
    // ud2 は定義されていない命令の例外。
    let mut ram = Ram::new(&[0x0F, 0x0B]);
    let mut cpu = fresh();
    assert_eq!(step(&mut cpu, &mut ram), Err(Exit::Trap(Trap::InvalidOpcode)));
    // RDRAND は、この実行器の対応範囲に無い (CPUID も名乗らない)。
    let mut ram = Ram::new(&[0x0F, 0xC7, 0xF0]);
    let mut cpu = fresh();
    let Err(Exit::Unsupported(unsupported)) = step(&mut cpu, &mut ram) else { panic!() };
    assert_eq!((unsupported.eip, &unsupported.bytes[..3]), (BASE, &[0x0F, 0xC7, 0xF0][..]));
    // hlt は利用者のコードには許されない。
    let mut ram = Ram::new(&[0xF4]);
    let mut cpu = fresh();
    assert_eq!(step(&mut cpu, &mut ram), Err(Exit::Trap(Trap::Privileged)));
}

#[test]
pub(super) fn an_instruction_longer_than_fifteen_bytes_is_refused() {
    let mut code = vec![0x66; 15];
    code.push(0x90);
    let mut ram = Ram::new(&code);
    let mut cpu = fresh();
    assert_eq!(step(&mut cpu, &mut ram), Err(Exit::Trap(Trap::TooLong)));
}

#[test]
pub(super) fn fetching_past_the_end_of_memory_faults_as_execute() {
    let mut ram = Ram::new(&[]);
    let mut cpu = Cpu::new(END - 1);
    // 最後の 1 バイトは 0 (add [eax], al の先頭) で、続きを読めない。
    let exit = step(&mut cpu, &mut ram).unwrap_err();
    assert!(matches!(exit, Exit::Fault(MemFault { access: Access::Execute, .. })), "{exit:?}");
}
