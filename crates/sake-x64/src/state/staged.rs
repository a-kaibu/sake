//! 一つの命令が書く途中の状態。どの命令も書く [`Core`] は命令ごとに写し、ベクトルと x87 の [`Vector`] は
//! 書く命令のときだけ写す。命令が書けない基底 (FS・GS) は写さない。

use sake_cpu::Flags;
use sake_cpu::fpu::Fpu;
use sake_cpu::sse::Mxcsr;

use super::{Bank, Cpu, High, Reg, RegRef, Width, XmmReg, put_xmm};

/// 汎用レジスタ、RIP、フラグ。
#[derive(Clone, Copy)]
pub(crate) struct Core {
    regs: Bank<u64>,
    pub(crate) rip: u64,
    pub(crate) flags: Flags,
}

impl Core {
    pub(crate) const fn reg(&self, reg: Reg) -> u64 {
        self.regs.get(reg)
    }

    #[flux_rs::spec(fn(&mut Self, Reg, u64))]
    pub(crate) const fn set_reg(&mut self, reg: Reg, value: u64) {
        self.regs.set(reg, value);
    }

    /// [`Cpu::part`] と同じ。
    pub(crate) const fn part(&self, width: Width, reg: RegRef) -> u64 {
        self.regs.part(width, reg)
    }

    /// [`Cpu::set_part`] と同じ。
    #[flux_rs::spec(fn(&mut Self, Width, RegRef, u64))]
    pub(crate) const fn set_part(&mut self, width: Width, reg: RegRef, value: u64) {
        self.regs.set_part(width, reg, value);
    }
}

/// XMM レジスタ、MXCSR、x87 の状態。
#[derive(Clone, Copy)]
pub(crate) struct Vector {
    xmm: [u128; 16],
    ymm_high: [u128; 16],
    pub(crate) mxcsr: Mxcsr,
    pub(crate) fpu: Fpu,
    pub(crate) fpu_high: High,
}

impl Vector {
    #[flux_rs::spec(fn(&mut Self, XmmReg, u128))]
    pub(crate) fn set_xmm(&mut self, reg: XmmReg, value: u128) {
        put_xmm(&mut self.xmm, reg, value);
    }

    #[flux_rs::spec(fn(&mut Self, XmmReg, u128))]
    pub(crate) fn set_ymm_high(&mut self, reg: XmmReg, value: u128) {
        put_xmm(&mut self.ymm_high, reg, value);
    }

    pub(crate) const fn zero_upper(&mut self) {
        self.ymm_high = [0; 16];
    }

    pub(crate) const fn zero_registers(&mut self) {
        (self.xmm, self.ymm_high) = ([0; 16], [0; 16]);
    }
}

impl Cpu {
    /// 汎用レジスタ、RIP、フラグの写し。
    pub(crate) const fn core(&self) -> Core {
        Core { regs: self.regs, rip: self.rip, flags: self.flags }
    }

    /// ベクトルと x87 の状態の写し。
    pub(crate) const fn vector(&self) -> Vector {
        Vector { xmm: self.xmm, ymm_high: self.ymm_high, mxcsr: self.mxcsr, fpu: self.fpu, fpu_high: self.fpu_high }
    }

    /// 汎用レジスタ、RIP、フラグを `core` にする。
    pub(crate) const fn adopt_core(&mut self, core: &Core) {
        (self.regs, self.rip, self.flags) = (core.regs, core.rip, core.flags);
    }

    /// ベクトルと x87 の状態を `vector` にする。
    pub(crate) const fn adopt_vector(&mut self, vector: &Vector) {
        (self.xmm, self.ymm_high, self.mxcsr, self.fpu, self.fpu_high) = (vector.xmm, vector.ymm_high, vector.mxcsr, vector.fpu, vector.fpu_high);
    }
}
