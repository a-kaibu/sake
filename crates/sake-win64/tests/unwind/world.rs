//! 試験のメモリと、呼び出しの前後の状態の比べ方。

use std::collections::BTreeMap;

use sake_harness::Rng;
use sake_isa::{Addr64, Bus, MemFault};
use sake_win64::unwind::{Function, Guest};
use sake_x64::{Cpu, Reg, XmmReg};

/// 呼び出した関数が保つ約束の汎用レジスタ。
pub const KEPT: [Reg; 8] = [Reg::Rbx, Reg::Rbp, Reg::Rsi, Reg::Rdi, Reg::R12, Reg::R13, Reg::R14, Reg::R15];
/// 関数を呼んだ直後の RSP。戻り先を指す。
pub const STACK: u64 = 0x7000_0000_0008;
pub const RETURN: u64 = 0x6000_0000_1234;

/// 全ての番地に内容があるメモリ: 書いた所は書いた値、イメージはその内容、他は番地から決まる値。
pub struct World {
    pub base: u64,
    pub image: Vec<u8>,
    pub table: Vec<Function>,
    pub written: BTreeMap<u64, u8>,
    pub seed: u64,
}

impl World {
    pub fn byte(&self, at: u64) -> u8 {
        let image = at.checked_sub(self.base).and_then(|at| usize::try_from(at).ok()).and_then(|at| self.image.get(at));
        self.written.get(&at).or(image).copied().unwrap_or_else(|| Rng::new((at ^ self.seed) | 1).byte())
    }

    pub fn copy(&self, at: Addr64, out: &mut [u8]) {
        for (place, byte) in (at.get()..).zip(out) {
            *byte = self.byte(place);
        }
    }

    pub fn write(&mut self, at: u64, bytes: &[u8]) {
        self.written.extend((at..).zip(bytes.iter().copied()));
    }
}

impl Bus<Addr64> for World {
    fn load(&mut self, at: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        self.copy(at, out);
        Ok(())
    }

    fn fetch(&mut self, at: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        Guest::load(self, at, out)
    }

    fn store(&mut self, at: Addr64, data: &[u8]) -> Result<(), MemFault<Addr64>> {
        self.write(at.get(), data);
        Ok(())
    }
}

impl Guest<MemFault<Addr64>> for World {
    fn load(&mut self, at: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        Bus::load(self, at, out)
    }

    fn function(&mut self, rva: u32) -> Option<Function> {
        self.table.iter().copied().find(|function| (function.start..function.end).contains(&rva))
    }
}

/// 無作為なレジスタ。番地として使えるように、正準の範囲に収める。
pub fn state(rng: &mut Rng, rip: u64) -> Cpu {
    let mut cpu = Cpu::new(rip);
    for bits in 0..16 {
        cpu.set_reg(Reg::from_bits(bits), rng.next() >> 18);
        cpu.set_xmm(XmmReg::from_bits(bits), u128::from(rng.next()) << 64 | u128::from(rng.next()));
    }
    cpu.set_reg(Reg::Rsp, STACK);
    cpu
}

/// 呼び出しから戻った状態との違い。
pub fn differences(unwound: &Cpu, called: &Cpu) -> Vec<String> {
    let mut found = Vec::new();
    for reg in KEPT {
        if unwound.reg(reg) != called.reg(reg) {
            found.push(format!("{reg:?} {:x} は {:x} のはず", unwound.reg(reg), called.reg(reg)));
        }
    }
    for reg in (6..16).map(XmmReg::from_bits) {
        if unwound.xmm(reg) != called.xmm(reg) {
            found.push(format!("{reg:?}"));
        }
    }
    if (unwound.rip, unwound.reg(Reg::Rsp)) != (RETURN, STACK + 8) {
        found.push(format!("rip {:x} rsp {:x}", unwound.rip, unwound.reg(Reg::Rsp)));
    }
    found
}
