//! CMPXCHG8B の契約。値の意味は checks/x86-oracle も実機と比べる。

use super::contract::{BASE, READ_ONLY, Ram, fresh};
use sake_cpu::exec::{Access, Cause, Exit, MemFault, step};
use sake_cpu::inst::Trap;
use sake_cpu::{Flags, Reg};

/// CMPXCHG8B は 8 バイトの両方の半分が等しいときだけ書き、違えば EDX:EAX へ読む。フラグは ZF だけが変わる。書けない
/// メモリでは、違うときも書き込みの失敗になり、状態は変わらない。レジスタの形は定義されていない。
#[test]
fn exchanging_eight_bytes_compares_both_halves() {
    let at = BASE + 0x100;
    let enter = |addr: u32, low: u32, high: u32| {
        let mut ram = Ram::new(&[0xF0, 0x0F, 0xC7, 0x0E]);
        for (offset, word) in [(0x100, 0x1111_2222_u32), (0x104, 0x3333_4444)] {
            ram.bytes[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
        }
        let mut cpu = fresh();
        for (reg, value) in [(Reg::Esi, addr), (Reg::Eax, low), (Reg::Edx, high), (Reg::Ebx, 5), (Reg::Ecx, 6)] {
            cpu.set_reg(reg, value);
        }
        cpu.flags = Flags::from_bits(Flags::STATUS & !Flags::ZF);
        (ram, cpu)
    };
    let (mut ram, mut cpu) = enter(at, 0x1111_2222, 0x3333_4444);
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!((ram.u32_at(at), ram.u32_at(at + 4)), (5, 6));
    assert_eq!((cpu.reg(Reg::Eax), cpu.reg(Reg::Edx), cpu.flags.bits() & Flags::STATUS), (0x1111_2222, 0x3333_4444, Flags::STATUS));
    for (low, high) in [(0x1111_2223, 0x3333_4444), (0x1111_2222, 0x3333_4445)] {
        let (mut ram, mut cpu) = enter(at, low, high);
        step(&mut cpu, &mut ram).unwrap();
        assert_eq!((ram.u32_at(at), ram.u32_at(at + 4)), (0x1111_2222, 0x3333_4444));
        assert_eq!((cpu.reg(Reg::Eax), cpu.reg(Reg::Edx), cpu.flags.bits() & Flags::STATUS), (0x1111_2222, 0x3333_4444, Flags::STATUS & !Flags::ZF));
    }
    let (mut ram, mut cpu) = enter(READ_ONLY, 1, 1);
    let before = cpu;
    assert!(matches!(step(&mut cpu, &mut ram), Err(Exit::Fault(MemFault { addr: READ_ONLY, access: Access::Write, cause: Cause::Protection }))));
    assert_eq!(cpu, before);
    let mut ram = Ram::new(&[0x0F, 0xC7, 0xCE]);
    assert_eq!(step(&mut fresh(), &mut ram), Err(Exit::Trap(Trap::InvalidOpcode)));
}
