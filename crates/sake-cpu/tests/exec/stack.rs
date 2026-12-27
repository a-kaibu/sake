//! スタックの積み下ろしの契約。

use sake_cpu::exec::step;
use sake_cpu::{Flags, Reg};
use crate::contract::{BASE, Ram, fresh};

#[test]
pub(super) fn push_and_pop_move_the_stack_by_four() {
    // push 0x11223344; pop eax
    let mut ram = Ram::new(&[0x68, 0x44, 0x33, 0x22, 0x11, 0x58]);
    let mut cpu = fresh();
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!(cpu.reg(Reg::Esp), 0x1FFC);
    assert_eq!(ram.u32_at(0x1FFC), 0x1122_3344);
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!((cpu.reg(Reg::Eax), cpu.reg(Reg::Esp), cpu.eip), (0x1122_3344, 0x2000, BASE + 6));
}

/// PUSHFW と POPFW (0x66 の接頭辞) は 2 バイトだけ動かし、POPFW は上の 16 ビットのフラグ (ID) を変えない。
#[test]
pub(super) fn word_flags_push_and_pop_two_bytes() {
    const ID: u32 = 1 << 21;
    // pushfw; popfw
    let mut ram = Ram::new(&[0x66, 0x9C, 0x66, 0x9D]);
    ram.bytes[0x1000 - 4..0x1000].fill(0xEE);
    let mut cpu = fresh();
    cpu.flags = Flags::from_bits(ID | Flags::IF | Flags::CF);
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!((cpu.reg(Reg::Esp), cpu.eip), (0x1FFE, BASE + 2));
    assert_eq!(ram.u32_at(0x1FFC), ((Flags::IF | (1 << 1) | Flags::CF) << 16) | 0xEEEE);
    // 積んだ語を ZF だけに替えて下ろす。IF は利用者のコードから変えられない。
    ram.bytes[0x1000 - 2..0x1000].copy_from_slice(&0x0040u16.to_le_bytes());
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!((cpu.reg(Reg::Esp), cpu.eip), (0x2000, BASE + 4));
    assert_eq!(cpu.flags.bits(), ID | Flags::IF | Flags::ZF | (1 << 1));
}

#[test]
pub(super) fn pop_into_memory_addressed_by_esp_uses_the_incremented_esp() {
    // pop dword [esp]: 宛先のアドレスは ESP を 4 進めた後で計算する。
    let mut ram = Ram::new(&[0x8F, 0x04, 0x24]);
    ram.bytes[0x1000 - 8..0x1000 - 4].copy_from_slice(&0xAABB_CCDDu32.to_le_bytes());
    let mut cpu = fresh();
    cpu.set_reg(Reg::Esp, 0x1FF8);
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!(cpu.reg(Reg::Esp), 0x1FFC);
    assert_eq!(ram.u32_at(0x1FFC), 0xAABB_CCDD);
}
