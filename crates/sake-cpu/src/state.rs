//! CPU の状態: レジスタ、フラグ、オペランドの幅。

/// 一つのスレッドの CPU の状態: 整数の部分 ([`Regs`]、`Deref` で直に触れる) と x87 の状態。
///
/// 一つの命令は整数の部分の写しの上で実行し、成功したら書き戻す。x87 の状態は x87 の命令の
/// ときだけ写す (毎命令の写しを小さく保つ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub struct Cpu {
    /// 整数のレジスタ、EIP、フラグ、セグメントの基底。
    #[save(1)]
    pub regs: Regs,
    /// x87 の状態。
    #[save(2)]
    pub fpu: crate::fpu::Fpu,
    /// SSE の状態。
    #[save(3)]
    pub sse: crate::sse::Sse,
    /// セグメントレジスタのセレクタ。
    #[save(4)]
    pub selectors: crate::segment::Selectors,
}

impl Cpu {
    /// 全てのレジスタが 0 で、`eip` から始まる状態 (x87 は FNINIT の後の状態)。
    ///
    /// # 契約
    /// - 後: 整数のレジスタが 0、EIP が `eip`、フラグが初期値、x87 が FNINIT の後の状態、SSE が電源投入の後の状態、セレクタが [`crate::segment::Selectors::WINDOWS`] @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    pub const fn new(eip: u32) -> Cpu {
        Cpu { regs: Regs::new(eip), fpu: crate::fpu::Fpu::INIT, sse: crate::sse::Sse::INIT, selectors: crate::segment::Selectors::WINDOWS }
    }

    /// FXSAVE の形の像の x87・MXCSR・XMM を読み込む (FXRSTOR、NtContinue の CONTEXT の拡張の部分)。
    /// 他の crate はこれを使い、結果を match で分ける (`?`・`.ok()`・`.is_err()` で読むと、篩型の検査器 Flux が
    /// 内部の誤りで止まる)。
    ///
    /// # 契約
    /// - 拒む: MXCSR の予約のビットが立っていれば、その値の `ReservedMxcsr` (何も変えない) @test(a_saved_context_restores_the_same_fpu)
    /// - 後: x87 と SSE の状態が像のもの @test(a_saved_context_restores_the_same_fpu)
    /// - 失敗: 何も変えない @test(a_saved_context_restores_the_same_fpu)
    #[flux_rs::spec(fn(&mut Self, &[u8; _]) -> Result<(), crate::sse::ReservedMxcsr>)]
    pub fn fx_restore(&mut self, bytes: &[u8; crate::context::FX_BYTES]) -> Result<(), crate::sse::ReservedMxcsr> {
        crate::context::fx_restore(&mut self.fpu, &mut self.sse, bytes)
    }
}

impl core::ops::Deref for Cpu {
    type Target = Regs;

    fn deref(&self) -> &Regs {
        &self.regs
    }
}

impl core::ops::DerefMut for Cpu {
    fn deref_mut(&mut self) -> &mut Regs {
        &mut self.regs
    }
}

/// CPU の整数の部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub struct Regs {
    #[save(1)]
    eax: u32,
    #[save(2)]
    ecx: u32,
    #[save(3)]
    edx: u32,
    #[save(4)]
    ebx: u32,
    #[save(5)]
    esp: u32,
    #[save(6)]
    ebp: u32,
    #[save(7)]
    esi: u32,
    #[save(8)]
    edi: u32,
    /// 次に実行する命令のアドレス。
    #[save(9)]
    pub eip: u32,
    /// EFLAGS。
    #[save(10)]
    pub flags: Flags,
    /// FS セグメントの基底 (スレッドごとの領域を指す)。
    #[save(11)]
    pub fs_base: u32,
    /// GS セグメントの基底。
    #[save(12)]
    pub gs_base: u32,
}

impl Regs {
    /// 全てのレジスタが 0 で、`eip` から始まる状態。
    ///
    /// # 契約
    /// - 後: 汎用レジスタとセグメントの基底が 0、EIP が `eip`、フラグが初期値 @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    pub const fn new(eip: u32) -> Regs {
        Regs {
            eax: 0,
            ecx: 0,
            edx: 0,
            ebx: 0,
            esp: 0,
            ebp: 0,
            esi: 0,
            edi: 0,
            eip,
            flags: Flags::INITIAL,
            fs_base: 0,
            gs_base: 0,
        }
    }

    /// レジスタ全体の値。
    ///
    /// # 契約
    /// - 後: `reg` の全体の値 @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    pub const fn reg(&self, reg: Reg) -> u32 {
        match reg {
            Reg::Eax => self.eax,
            Reg::Ecx => self.ecx,
            Reg::Edx => self.edx,
            Reg::Ebx => self.ebx,
            Reg::Esp => self.esp,
            Reg::Ebp => self.ebp,
            Reg::Esi => self.esi,
            Reg::Edi => self.edi,
        }
    }

    /// レジスタ全体を書く。
    ///
    /// # 契約
    /// - 後: `reg` の全体が `value` で、他のレジスタは同じ @test(registers_parts_and_flags_read_back_what_was_written)
    #[flux_rs::spec(fn(&mut Self, Reg, u32))]
    pub const fn set_reg(&mut self, reg: Reg, value: u32) {
        match reg {
            Reg::Eax => self.eax = value,
            Reg::Ecx => self.ecx = value,
            Reg::Edx => self.edx = value,
            Reg::Ebx => self.ebx = value,
            Reg::Esp => self.esp = value,
            Reg::Ebp => self.ebp = value,
            Reg::Esi => self.esi = value,
            Reg::Edi => self.edi = value,
        }
    }

    /// レジスタの一部の値 (上位は 0)。
    ///
    /// # 契約
    /// - 後: `at` の部分の値 (上位は 0) @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    #[flux_rs::spec(fn(&Self, RegRef[@reg, @part]) -> u32{v:
        if part == Part::Low8 || part == Part::High8 { v < 256 } else if part == Part::Low16 { v < 65536 } else { true }
    })]
    pub const fn part(&self, at: RegRef) -> u32 {
        let value = self.reg(at.reg);
        match at.part {
            Part::Low8 => value % 256,
            Part::High8 => (value / 256) % 256,
            Part::Low16 => value % 65_536,
            Part::Full => value,
        }
    }

    /// レジスタの一部を書く。他の部分は変えない。
    ///
    /// # 契約
    /// - 後: `at` の部分が `value` の下位で、同じレジスタの他の部分と他のレジスタは同じ @test(registers_parts_and_flags_read_back_what_was_written)
    #[flux_rs::spec(fn(&mut Self, RegRef, u32))]
    pub const fn set_part(&mut self, at: RegRef, value: u32) {
        let old = self.reg(at.reg);
        let new = match at.part {
            Part::Low8 => (old & !0xFF) | (value & 0xFF),
            Part::High8 => (old & !0xFF00) | ((value & 0xFF) << 8),
            Part::Low16 => (old & !0xFFFF) | (value & 0xFFFF),
            Part::Full => value,
        };
        self.set_reg(at.reg, new);
    }
}

#[cfg(test)]
mod tests;

mod reg;
pub use self::reg::{Width, RegBits, Reg, Part, RegRef};
mod flags;
pub use self::flags::{Masked, Flags};
