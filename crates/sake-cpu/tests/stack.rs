//! 8 つのレジスタを一度に積み下ろしする命令 (PUSHA・POPA) の、スタックの並び。

use sake_cpu::exec::{Bus, step};
use sake_cpu::{Cpu, Reg};
use sake_harness::{CODE, DATA, Ram};

/// PUSHA と POPA (0x66 の接頭辞) は、8 つのレジスタの下の 16 ビットを 16 バイトに並べて動かす。POPA はレジスタの上の
/// 16 ビットを変えず、積んであった SP を捨てる。体験版 2199 (AnimeGameSystem) の描画がこの組でレジスタを保つ。
#[test]
fn all_registers_push_and_pop_as_words() {
    let top = DATA + 0x100;
    let mut ram = Ram::new(false);
    // pusha; popa
    ram.code_mut()[..4].copy_from_slice(&[0x66, 0x60, 0x66, 0x61]);
    ram.store(top - 20, &[0xEE; 20]).unwrap();
    let others = Reg::ALL.into_iter().filter(|reg| *reg != Reg::Esp);
    let mut cpu = Cpu::new(CODE);
    cpu.set_reg(Reg::Esp, top);
    for reg in others.clone() {
        cpu.set_reg(reg, 0xA0B0_C0D0 + reg.number() * 0x0101_0101);
    }
    let before = cpu;
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!((cpu.reg(Reg::Esp), cpu.eip), (top - 16, CODE + 2));
    // 低い番地から DI・SI・BP・命令の前の SP・BX・DX・CX・AX。その下の 4 バイトは書かない。
    let [low, high, ..] = top.to_le_bytes();
    let mut seen = [0; 20];
    ram.load(top - 20, &mut seen).unwrap();
    assert_eq!(seen, [0xEE, 0xEE, 0xEE, 0xEE, 0xD7, 0xC7, 0xD6, 0xC6, 0xD5, 0xC5, low, high, 0xD3, 0xC3, 0xD2, 0xC2, 0xD1, 0xC1, 0xD0, 0xC0]);
    // 全てのレジスタと積んだ SP を替えてから下ろす。
    for reg in others.clone() {
        cpu.set_reg(reg, 0x1234_5678);
    }
    ram.store(top - 10, &[0x77; 2]).unwrap();
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!((cpu.reg(Reg::Esp), cpu.eip), (top, CODE + 4));
    for reg in others {
        assert_eq!(cpu.reg(reg), 0x1234_0000 | (before.reg(reg) & 0xFFFF), "{reg:?}");
    }
}
