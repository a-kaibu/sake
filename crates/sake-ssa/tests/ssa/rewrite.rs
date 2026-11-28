//! 自分の命令を書き換えるブロック: 書き換えた命令の後で止まり、持ち上げ直して続けた結果が参照
//! 実行器と一致する (直接の書き込みと、同じ内容を別のアドレスに見せた別名からの書き込み)。

use proptest::prelude::*;
use sake_cpu::exec::{Bus, MemFault, step};
use sake_cpu::{Cpu, Reg};
use sake_ssa::eval::{eval, eval_watched};
use sake_ssa::lift::lift;

use crate::harness::{CODE, DATA, Ram};

/// `mov byte [CODE + at], value` (7 バイト) の後に NOP を並べた、自分を書き換えるプログラム。
fn program(at: u32, value: u8) -> Ram {
    let mut ram = Ram::new();
    ram.code_writable = true;
    ram.bytes[..0x200].fill(0x90);
    let target = CODE.wrapping_add(at).to_le_bytes();
    ram.bytes[..7].copy_from_slice(&[0xC6, 0x05, target[0], target[1], target[2], target[3], value]);
    ram
}

/// 持ち上げては実行し、書き換えで止まったら持ち上げ直して続ける。実行した命令の数を返す。
fn run_blocks<B: Bus>(cpu: &mut Cpu, bus: &mut B, run: impl Fn(&sake_ssa::ir::Block, &Cpu, &mut B) -> sake_ssa::eval::Ran) -> usize {
    let mut total = 0usize;
    loop {
        let block = lift(bus, cpu.eip, None);
        let ran = run(&block, cpu, bus);
        assert_eq!(ran.fault, None);
        *cpu = ran.cpu;
        total = total.wrapping_add(ran.steps);
        if !ran.rewritten {
            return total;
        }
    }
}

fn reference<B: Bus>(cpu: &mut Cpu, bus: &mut B, steps: usize) {
    for _ in 0..steps {
        step(cpu, bus).unwrap();
    }
}

/// 直接の書き込みで、次の命令・先の命令・既に実行した命令を書き換える。
#[test]
fn a_block_that_rewrites_its_own_code_stops_after_the_write() {
    // 0x40 = INC EAX、0x48 = DEC EAX、0x41 = INC ECX、0x90 = NOP。
    for at in [0u32, 3, 7, 8, 20, 63, 70] {
        for value in [0x40u8, 0x48, 0x41, 0x90] {
            let mut ram = program(at, value);
            let mut cpu = Cpu::new(CODE);
            let block = lift(&mut ram, CODE, None);
            let first = eval(&block, &cpu, &mut ram.clone()).unwrap();
            let inside = at < block.end.wrapping_sub(CODE);
            assert_eq!((first.steps == 1, first.rewritten), (inside, inside), "{at} {value:#x}");
            let steps = run_blocks(&mut cpu, &mut ram, |block, cpu, bus| eval(block, cpu, bus).unwrap());
            let mut expected_ram = program(at, value);
            let mut expected = Cpu::new(CODE);
            reference(&mut expected, &mut expected_ram, steps);
            assert_eq!((cpu, &ram), (expected, &expected_ram), "{at} {value:#x}");
        }
    }
}

/// 命令の領域を ALIAS にも見せるメモリ。ALIAS への書き込みは命令の領域を書き換える。
struct Aliased {
    ram: Ram,
}

/// 命令の領域の別名 (書き込みだけ)。
const ALIAS: u32 = DATA.wrapping_add(0x1000);

impl Aliased {
    fn into_code(addr: u32) -> u32 {
        if (ALIAS..ALIAS.wrapping_add(0x200)).contains(&addr) { addr.wrapping_sub(ALIAS).wrapping_add(CODE) } else { addr }
    }

    fn code(&self) -> &[u8] {
        &self.ram.bytes[..0x200]
    }
}

impl Bus for Aliased {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.ram.load(Aliased::into_code(addr), out)
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.ram.fetch(addr, out)
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        self.ram.store(Aliased::into_code(addr), data)
    }
}

/// `mov byte [ALIAS + at], value` の後に NOP を並べる。
fn aliased(at: u32, value: u8) -> Aliased {
    let mut ram = program(at, value);
    let target = ALIAS.wrapping_add(at).to_le_bytes();
    ram.bytes[2..6].copy_from_slice(&target);
    Aliased { ram }
}

proptest! {
    /// 別名から書き換えても、書き換わったかを問う `eval_watched` はその命令の後で止まり、
    /// 続けた結果が参照実行器と一致する。範囲の重なりだけを見る `eval` は気づかない。
    #[test]
    fn a_write_through_an_alias_is_seen_by_the_watch(at in 7u32..64, value in prop::sample::select(vec![0x40u8, 0x48, 0x41, 0x43])) {
        let mut bus = aliased(at, value);
        let mut cpu = Cpu::new(CODE);
        let steps = run_blocks(&mut cpu, &mut bus, |block, cpu, bus| {
            let before = bus.code().to_vec();
            eval_watched(block, cpu, bus, |bus| bus.code() != before.as_slice()).unwrap()
        });
        let mut expected_bus = aliased(at, value);
        let mut expected = Cpu::new(CODE);
        reference(&mut expected, &mut expected_bus, steps);
        prop_assert_eq!(cpu, expected);
        prop_assert_ne!(cpu.reg(Reg::Eax).wrapping_add(cpu.reg(Reg::Ecx)).wrapping_add(cpu.reg(Reg::Ebx)), 0);
        prop_assert_eq!(bus.code(), expected_bus.code());
        let mut blind = aliased(at, value);
        let block = lift(&mut blind, CODE, None);
        prop_assert!(!eval(&block, &Cpu::new(CODE), &mut blind).unwrap().rewritten);
    }
}
