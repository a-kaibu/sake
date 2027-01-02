//! CPU の状態: 16 個の 64 ビットの汎用レジスタ、RIP、フラグ、FS・GS の基底、16 個の 128 ビットの XMM レジスタと MXCSR、x87 の状態。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_cpu::Flags;
use sake_cpu::alu::low32;
use sake_cpu::fpu::Fpu;
use sake_cpu::segment::Selectors;
use sake_cpu::sse::Mxcsr;

mod register;
mod segment;
mod system;
mod staged;
mod width;
pub use register::{ByteHigh, Reg, RegRef, XmmReg};
pub use width::Width;
pub use segment::SegmentLoad;
pub use system::{DescriptorRequest, Stored, SystemStore};
pub(crate) use system::StoreTo;
pub(crate) use staged::{Core, Vector};

/// `value` が 48 ビットの正準の番地 (ビット 47 から 63 が全て同じ) か。
///
/// # 契約
/// - 後: ビット 47 を符号として広げた値が `value` と同じなら `true` @test(canonical_addresses_end_at_bit_47)
#[must_use]
pub const fn canonical(value: u64) -> bool {
    const TOP: u64 = 1 << 47;
    const LOW: u64 = 0xFFFF_FFFF_FFFF;
    ((value & LOW) ^ TOP).wrapping_sub(TOP) == value
}

/// XMM レジスタの組の `reg` へ `value` を書く。
#[flux_rs::spec(fn(&mut [u128; 16], XmmReg, u128))]
fn put_xmm(xmm: &mut [u128; 16], reg: XmmReg, value: u128) {
    if let Some(slot) = xmm.get_mut(usize::from(reg.number())) {
        *slot = value;
    }
}

/// 一つのスレッドの CPU の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Cpu {
    /// 番号の順の汎用レジスタ。
    regs: Bank<u64>,
    /// 次に実行する命令の番地。
    pub rip: u64,
    /// RFLAGS (上の 32 ビットは常に 0)。
    pub flags: Flags,
    /// FS の基底。
    pub fs_base: u64,
    /// GS の基底。
    pub gs_base: u64,
    /// セグメントレジスタのセレクタ。FS・GS の番地には基底を使う。
    pub selectors: Selectors,
    /// 番号の順の XMM レジスタ (小さい順のバイトの 128 ビットの値)。
    xmm: [u128; 16],
    /// YMM レジスタの上の 128 ビット (下の 128 ビットは XMM)。
    ymm_high: [u128; 16],
    /// SSE の制御と状態のレジスタ。
    pub mxcsr: Mxcsr,
    /// x87 の状態 (FIP・FDP は下の 32 ビット)。
    pub fpu: Fpu,
    /// FIP・FDP の上の 32 ビット。
    pub fpu_high: High,
}

/// 汎用レジスタごとに一つの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Bank<T>([T; 16]);

impl<T: Copy> Bank<T> {
    /// # 契約
    /// - 後: レジスタの番号の順の値 `values` を持つ組 @test(registers_follow_their_encoding)
    #[must_use]
    pub const fn new(values: [T; 16]) -> Bank<T> {
        Bank(values)
    }

    /// # 契約
    /// - 後: レジスタの番号の順の値 @test(registers_follow_their_encoding)
    #[must_use]
    pub const fn values(self) -> [T; 16] {
        self.0
    }

    /// # 契約
    /// - 後: `reg` の値 @test(registers_follow_their_encoding)
    #[must_use]
    pub const fn get(&self, reg: Reg) -> T {
        let [rax, rcx, rdx, rbx, rsp, rbp, rsi, rdi, r8, r9, r10, r11, r12, r13, r14, r15] = self.0;
        match reg {
            Reg::Rax => rax,
            Reg::Rcx => rcx,
            Reg::Rdx => rdx,
            Reg::Rbx => rbx,
            Reg::Rsp => rsp,
            Reg::Rbp => rbp,
            Reg::Rsi => rsi,
            Reg::Rdi => rdi,
            Reg::R8 => r8,
            Reg::R9 => r9,
            Reg::R10 => r10,
            Reg::R11 => r11,
            Reg::R12 => r12,
            Reg::R13 => r13,
            Reg::R14 => r14,
            Reg::R15 => r15,
        }
    }

    /// # 契約
    /// - 後: `reg` が `value`、他は同じ @test(registers_follow_their_encoding)
    pub const fn set(&mut self, reg: Reg, value: T) {
        match reg {
            Reg::Rax => self.0[0] = value,
            Reg::Rcx => self.0[1] = value,
            Reg::Rdx => self.0[2] = value,
            Reg::Rbx => self.0[3] = value,
            Reg::Rsp => self.0[4] = value,
            Reg::Rbp => self.0[5] = value,
            Reg::Rsi => self.0[6] = value,
            Reg::Rdi => self.0[7] = value,
            Reg::R8 => self.0[8] = value,
            Reg::R9 => self.0[9] = value,
            Reg::R10 => self.0[10] = value,
            Reg::R11 => self.0[11] = value,
            Reg::R12 => self.0[12] = value,
            Reg::R13 => self.0[13] = value,
            Reg::R14 => self.0[14] = value,
            Reg::R15 => self.0[15] = value,
        }
    }
}

/// x87 の最後の命令とオペランドの番地 (FIP・FDP) の上の 32 ビット。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct High {
    /// FIP の上の 32 ビット。
    pub ip: u32,
    /// FDP の上の 32 ビット。
    pub data: u32,
}

impl High {
    /// FNINIT の後の値。
    pub const ZERO: High = High { ip: 0, data: 0 };
}

impl Cpu {
    /// 全てのレジスタが 0 で、`rip` から始まる状態。
    ///
    /// # 契約
    /// - 後: セレクタが 64 ビットの Windows の値、汎用レジスタ・基底・XMM レジスタが 0、RIP が `rip`、フラグと MXCSR が初期値、x87 が FNINIT の後の状態 @test(registers_follow_their_encoding)
    #[must_use]
    pub const fn new(rip: u64) -> Cpu {
        Cpu { regs: Bank::new([0; 16]), rip, flags: Flags::INITIAL, fs_base: 0, gs_base: 0, selectors: Selectors::LONG_WINDOWS, xmm: [0; 16], ymm_high: [0; 16], mxcsr: Mxcsr::INIT, fpu: Fpu::INIT, fpu_high: High::ZERO }
    }

    /// レジスタの 64 ビットの値。
    ///
    /// # 契約
    /// - 後: `reg` の値 @test(registers_follow_their_encoding)
    #[must_use]
    pub const fn reg(&self, reg: Reg) -> u64 {
        self.regs.get(reg)
    }

    /// レジスタの 64 ビットの値を書く。
    ///
    /// # 契約
    /// - 後: `reg` が `value`、他は同じ @test(registers_follow_their_encoding)
    #[flux_rs::spec(fn(&mut Self, Reg, u64))]
    pub const fn set_reg(&mut self, reg: Reg, value: u64) {
        self.regs.set(reg, value);
    }

    /// XMM レジスタの値。
    ///
    /// # 契約
    /// - 後: `reg` の値 @test(registers_follow_their_encoding)
    #[must_use]
    pub fn xmm(&self, reg: XmmReg) -> u128 {
        self.xmm.get(usize::from(reg.number())).copied().absent(Absent::PastEnd, 0)
    }

    /// XMM レジスタの値を書く。
    ///
    /// # 契約
    /// - 後: `reg` が `value`、他は同じ @test(registers_follow_their_encoding)
    #[flux_rs::spec(fn(&mut Self, XmmReg, u128))]
    pub fn set_xmm(&mut self, reg: XmmReg, value: u128) {
        put_xmm(&mut self.xmm, reg, value);
    }

    /// YMM レジスタの上の 128 ビット。
    ///
    /// # 契約
    /// - 後: `reg` の上の 128 ビット @test(registers_follow_their_encoding)
    #[must_use]
    pub fn ymm_high(&self, reg: XmmReg) -> u128 {
        self.ymm_high.get(usize::from(reg.number())).copied().absent(Absent::PastEnd, 0)
    }

    /// YMM レジスタの上の 128 ビットを書く。
    ///
    /// # 契約
    /// - 後: `reg` の上の 128 ビットが `value`、XMM と他のレジスタは同じ @test(registers_follow_their_encoding)
    #[flux_rs::spec(fn(&mut Self, XmmReg, u128))]
    pub fn set_ymm_high(&mut self, reg: XmmReg, value: u128) {
        put_xmm(&mut self.ymm_high, reg, value);
    }

    /// 幅 `width` のレジスタの部分の値 (上は 0)。
    ///
    /// # 契約
    /// - 後: 下の部分なら下の `width` のビット、上位のバイトならビット 8 から 15 @test(writes_keep_or_clear_the_upper_bits)
    #[must_use]
    pub const fn part(&self, width: Width, reg: RegRef) -> u64 {
        self.regs.part(width, reg)
    }

    /// 幅 `width` のレジスタの部分へ書く。32 ビットの書き込みは上の 32 ビットを 0 にし、8・16 ビットの書き込みは
    /// 他のビットを保つ。
    ///
    /// # 契約
    /// - 後: 部分が `value` の下の `width` のビット。幅が 32 なら上の 32 ビットは 0、8・16 なら他のビットは同じ @test(writes_keep_or_clear_the_upper_bits)
    #[flux_rs::spec(fn(&mut Self, Width, RegRef, u64))]
    pub const fn set_part(&mut self, width: Width, reg: RegRef, value: u64) {
        self.regs.set_part(width, reg, value);
    }
}

impl Bank<u64> {
    /// 幅 `width` のレジスタの部分の値 (上は 0)。
    const fn part(&self, width: Width, reg: RegRef) -> u64 {
        match reg {
            RegRef::Low(reg) => self.get(reg) & width.mask(),
            RegRef::High(high) => (self.get(high.owner()) >> 8) & 0xFF,
        }
    }

    /// 幅 `width` のレジスタの部分へ書く ([`Cpu::set_part`])。
    #[flux_rs::spec(fn(&mut Self, Width, RegRef, u64))]
    const fn set_part(&mut self, width: Width, reg: RegRef, value: u64) {
        let value = value & width.mask();
        match reg {
            RegRef::Low(reg) => {
                let kept = match width {
                    Width::W8 | Width::W16 => self.get(reg) & !width.mask(),
                    Width::W32 | Width::W64 => 0,
                };
                self.set(reg, kept | value);
            }
            RegRef::High(high) => {
                let kept = self.get(high.owner()) & !0xFF00;
                self.set(high.owner(), kept | ((value & 0xFF) << 8));
            }
        }
    }
}

/// `width` が 32 ビットまでなら sake-cpu の同じ幅。
pub(crate) const fn narrow(width: Width) -> Option<sake_cpu::Width> {
    match width {
        Width::W8 => Some(sake_cpu::Width::W8),
        Width::W16 => Some(sake_cpu::Width::W16),
        Width::W32 => Some(sake_cpu::Width::W32),
        Width::W64 => None,
    }
}

/// `value` の上の 32 ビット。
pub(crate) const fn high32(value: u64) -> u32 {
    low32(value >> 32)
}

/// 64 ビットの値の、下と上の 32 ビット。
pub(crate) const fn halves(value: u64) -> (u32, u32) {
    (low32(value), low32(value >> 32))
}

#[cfg(test)]
mod tests;
