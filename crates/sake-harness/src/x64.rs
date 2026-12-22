//! 64 ビットの x86 の差分試験の、CPU ごとに違う所 ([`Guest`])。

use sake_cpu::Flags;
use sake_isa::{Addr64, Bus};
use sake_x64::exec::{fetch_decode, step};
use sake_x64::{Cpu, Reg};

use crate::wide::{CODE, DATA, Guest, put, value};
use crate::{Flat, Rng};

/// 無作為な一つの命令のバイト列: 接頭辞、REX、番号、続き。続きを同じバイトで埋めることが多い (変位と即値が小さい数か負の数になる)。
#[must_use]
pub fn encoding(rng: &mut Rng) -> [u8; 15] {
    let mut head = Vec::new();
    if rng.below(4) == 0 {
        head.extend(rng.pick(&[0x66, 0x66, 0x67, 0x64, 0x65, 0xF0]));
    }
    if rng.below(4) != 0 {
        head.push(0x40 | (rng.byte() & 0x0F));
    }
    if rng.below(3) == 0 {
        head.push(0x0F);
    }
    let mut bytes: [u8; 15] = std::array::from_fn(|_| rng.byte());
    put(&mut bytes, 0, &head);
    if let Some(fill) = rng.pick(&[None, Some(0u8), Some(0), Some(0xFF)]).flatten() {
        for byte in bytes.iter_mut().skip(head.len().wrapping_add(3)) {
            *byte = fill;
        }
    }
    bytes
}

impl Guest for Cpu {
    /// HLT (利用者のコードには許されない命令)。
    const BLANK: u8 = 0xF4;
    const LONGEST: usize = 15;

    fn entry(rng: &mut Rng) -> Cpu {
        let mut cpu = Cpu::new(CODE);
        for reg in Reg::ALL {
            let value = value(rng);
            cpu.set_reg(reg, value);
        }
        cpu.set_reg(Reg::Rsp, DATA.wrapping_add(0x2000).wrapping_add(rng.below(64)));
        cpu.fs_base = rng.below(0x40);
        cpu.gs_base = if rng.chance() { 0 } else { rng.next() & 0xFFF8 };
        cpu.flags = Flags::from_bits((rng.word() & (Flags::STATUS | Flags::DF)) | Flags::IF);
        cpu
    }

    fn encoding(rng: &mut Rng, _before: &[u8]) -> Vec<u8> {
        encoding(rng).into()
    }

    fn length(ram: &mut Flat, pc: u64) -> Option<usize> {
        fetch_decode(ram, pc).ok().map(|inst| usize::from(inst.len))
    }

    fn step<B: Bus<Addr64>>(&mut self, bus: &mut B) -> bool {
        step(self, bus).is_ok()
    }

    fn pc(&self) -> u64 {
        self.rip
    }

    fn shown(&self) -> String {
        let regs: Vec<String> = Reg::ALL.map(|reg| format!("{reg:?}={:#x}", self.reg(reg))).into();
        format!("{} rip={:#x} flags={:#x}", regs.join(" "), self.rip, self.flags.bits())
    }
}
