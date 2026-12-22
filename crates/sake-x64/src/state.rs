//! CPU の状態: 16 個の 64 ビットの汎用レジスタ、RIP、フラグ、FS・GS の基底、16 個の 128 ビットの XMM レジスタと MXCSR、x87 の状態。

use sake_cpu::Flags;
use sake_cpu::alu::low32;
use sake_cpu::fpu::Fpu;
use sake_cpu::sse::Mxcsr;

/// オペランドの幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// 8 ビット。
    W8,
    /// 16 ビット。
    W16,
    /// 32 ビット。
    W32,
    /// 64 ビット。
    W64,
}

impl Width {
    /// ビット数。
    ///
    /// # 契約
    /// - 後: 8・16・32・64 のどれか @flux @test(widths_cut_and_extend)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32{v: v == 8 || v == 16 || v == 32 || v == 64})]
    pub const fn bits(self) -> u32 {
        match self {
            Width::W8 => 8,
            Width::W16 => 16,
            Width::W32 => 32,
            Width::W64 => 64,
        }
    }

    /// バイト数。
    ///
    /// # 契約
    /// - 後: 1・2・4・8 のどれか @flux @test(widths_cut_and_extend)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u8{v: v == 1 || v == 2 || v == 4 || v == 8})]
    pub const fn bytes(self) -> u8 {
        match self {
            Width::W8 => 1,
            Width::W16 => 2,
            Width::W32 => 4,
            Width::W64 => 8,
        }
    }

    /// 幅の全てのビット。
    ///
    /// # 契約
    /// - 後: 下の `bits` ビットが 1 の値 @test(widths_cut_and_extend)
    ///
    /// 篩型で絞らない: ビットの印で、数としての範囲に意味は無い
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u64)]
    pub const fn mask(self) -> u64 {
        match self {
            Width::W8 => 0xFF,
            Width::W16 => 0xFFFF,
            Width::W32 => 0xFFFF_FFFF,
            Width::W64 => u64::MAX,
        }
    }

    /// 符号のビット。
    ///
    /// # 契約
    /// - 後: 幅の最上位のビットだけが 1 の値 @test(widths_cut_and_extend)
    ///
    /// 篩型で絞らない: ビットの印で、数としての範囲に意味は無い
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u64)]
    pub const fn sign(self) -> u64 {
        match self {
            Width::W8 => 0x80,
            Width::W16 => 0x8000,
            Width::W32 => 0x8000_0000,
            Width::W64 => 0x8000_0000_0000_0000,
        }
    }

    /// 幅の値を 64 ビットへ符号拡張する。
    ///
    /// # 契約
    /// - 後: `value` の下の `bits` ビットを符号つきの数として 64 ビットに広げた値 @test(widths_cut_and_extend)
    ///
    /// 篩型で絞らない: 値は全てのビットの並び
    #[must_use]
    #[flux_rs::spec(fn(Self, u64) -> u64)]
    pub const fn sign_extend(self, value: u64) -> u64 {
        let value = value & self.mask();
        // 符号のビットを反転して引くと、立っていれば上が全て 1 になる。
        (value ^ self.sign()).wrapping_sub(self.sign())
    }
}

/// 汎用レジスタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Reg {
    /// RAX (番号 0)。
    Rax,
    /// RCX (番号 1)。
    Rcx,
    /// RDX (番号 2)。
    Rdx,
    /// RBX (番号 3)。
    Rbx,
    /// RSP (番号 4)。
    Rsp,
    /// RBP (番号 5)。
    Rbp,
    /// RSI (番号 6)。
    Rsi,
    /// RDI (番号 7)。
    Rdi,
    /// R8。
    R8,
    /// R9。
    R9,
    /// R10。
    R10,
    /// R11。
    R11,
    /// R12。
    R12,
    /// R13。
    R13,
    /// R14。
    R14,
    /// R15。
    R15,
}

impl Reg {
    /// 命令の中の番号の順の、全てのレジスタ。
    pub const ALL: [Reg; 16] = [
        Reg::Rax,
        Reg::Rcx,
        Reg::Rdx,
        Reg::Rbx,
        Reg::Rsp,
        Reg::Rbp,
        Reg::Rsi,
        Reg::Rdi,
        Reg::R8,
        Reg::R9,
        Reg::R10,
        Reg::R11,
        Reg::R12,
        Reg::R13,
        Reg::R14,
        Reg::R15,
    ];

    /// 番号の下 4 ビットのレジスタ。
    ///
    /// # 契約
    /// - 後: 番号が `bits` を 16 で割った余りのレジスタ @test(registers_follow_their_encoding)
    ///
    /// 篩型で絞らない: 番号は剰余で取り、どの値も受け付ける
    #[must_use]
    #[flux_rs::spec(fn(u8) -> Reg)]
    pub const fn from_bits(bits: u8) -> Reg {
        match bits % 16 {
            0 => Reg::Rax,
            1 => Reg::Rcx,
            2 => Reg::Rdx,
            3 => Reg::Rbx,
            4 => Reg::Rsp,
            5 => Reg::Rbp,
            6 => Reg::Rsi,
            7 => Reg::Rdi,
            8 => Reg::R8,
            9 => Reg::R9,
            10 => Reg::R10,
            11 => Reg::R11,
            12 => Reg::R12,
            13 => Reg::R13,
            14 => Reg::R14,
            _ => Reg::R15,
        }
    }

    /// 番号 ([`Reg::ALL`] の中の位置)。
    ///
    /// # 契約
    /// - 後: 0 から 15 の番号 (from_bits の逆) @test(registers_follow_their_encoding)
    #[must_use]
    #[flux_rs::spec(fn(Reg) -> u8{v: v < 16})]
    pub const fn number(self) -> u8 {
        match self {
            Reg::Rax => 0,
            Reg::Rcx => 1,
            Reg::Rdx => 2,
            Reg::Rbx => 3,
            Reg::Rsp => 4,
            Reg::Rbp => 5,
            Reg::Rsi => 6,
            Reg::Rdi => 7,
            Reg::R8 => 8,
            Reg::R9 => 9,
            Reg::R10 => 10,
            Reg::R11 => 11,
            Reg::R12 => 12,
            Reg::R13 => 13,
            Reg::R14 => 14,
            Reg::R15 => 15,
        }
    }

    /// 番号の下の 3 ビット (REX の無い番号)。
    ///
    /// # 契約
    /// - 後: 番号を 8 で割った余り @test(registers_follow_their_encoding)
    #[must_use]
    #[flux_rs::spec(fn(Reg) -> u8{v: v < 8})]
    pub const fn low(self) -> u8 {
        match self {
            Reg::Rax | Reg::R8 => 0,
            Reg::Rcx | Reg::R9 => 1,
            Reg::Rdx | Reg::R10 => 2,
            Reg::Rbx | Reg::R11 => 3,
            Reg::Rsp | Reg::R12 => 4,
            Reg::Rbp | Reg::R13 => 5,
            Reg::Rsi | Reg::R14 => 6,
            Reg::Rdi | Reg::R15 => 7,
        }
    }
}

/// XMM レジスタの番号 (0 から 15)。
#[flux_rs::refined_by(n: int)]
#[flux_rs::invariant(0 <= n && n < 16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct XmmReg(#[flux_rs::field({u8[n] | n < 16})] u8);

impl XmmReg {
    /// 番号の順の 16 個。
    pub const ALL: [XmmReg; 16] = [
        XmmReg(0),
        XmmReg(1),
        XmmReg(2),
        XmmReg(3),
        XmmReg(4),
        XmmReg(5),
        XmmReg(6),
        XmmReg(7),
        XmmReg(8),
        XmmReg(9),
        XmmReg(10),
        XmmReg(11),
        XmmReg(12),
        XmmReg(13),
        XmmReg(14),
        XmmReg(15),
    ];

    /// 番号の下 4 ビットのレジスタ。
    ///
    /// # 契約
    /// - 後: 番号が `bits` を 16 で割った余りのレジスタ @flux @test(registers_follow_their_encoding)
    #[must_use]
    #[flux_rs::spec(fn(bits: u8) -> XmmReg[bits % 16])]
    pub const fn from_bits(bits: u8) -> XmmReg {
        XmmReg(bits % 16)
    }

    /// 番号 (0 から 15)。
    ///
    /// # 契約
    /// - 後: 番号 @flux @test(registers_follow_their_encoding)
    #[must_use]
    #[flux_rs::spec(fn(XmmReg[@n]) -> u8[n])]
    pub const fn number(self) -> u8 {
        self.0
    }

    /// 番号の下の 3 ビット (REX の無い番号)。
    ///
    /// # 契約
    /// - 後: 番号を 8 で割った余り @flux @test(registers_follow_their_encoding)
    #[must_use]
    #[flux_rs::spec(fn(XmmReg[@n]) -> u8[n % 8])]
    pub const fn low(self) -> u8 {
        self.0 % 8
    }
}

/// 上位のバイトを持つレジスタ (REX の無い命令の番号 4 から 7)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByteHigh {
    /// AH。
    Ah,
    /// CH。
    Ch,
    /// DH。
    Dh,
    /// BH。
    Bh,
}

impl ByteHigh {
    /// 持ち主のレジスタ。
    ///
    /// # 契約
    /// - 後: AH なら RAX、CH なら RCX、DH なら RDX、BH なら RBX @test(high_bytes_need_no_rex)
    #[must_use]
    pub const fn owner(self) -> Reg {
        match self {
            ByteHigh::Ah => Reg::Rax,
            ByteHigh::Ch => Reg::Rcx,
            ByteHigh::Dh => Reg::Rdx,
            ByteHigh::Bh => Reg::Rbx,
        }
    }
}

/// オペランドになるレジスタの部分。幅は命令が持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegRef {
    /// 下の、命令の幅のビット。
    Low(Reg),
    /// ビット 8 から 15 (幅は 8 ビットに限る)。
    High(ByteHigh),
}

impl RegRef {
    /// ModRM などの番号 `bits` (REX の拡張を含む) が指す、幅 `width` のレジスタ。
    ///
    /// # 契約
    /// - 後: REX の無い 8 ビットの命令の番号 4 から 7 なら AH・CH・DH・BH、他は番号のレジスタの下の部分 @test(high_bytes_need_no_rex)
    ///
    /// 篩型で絞らない: 番号は剰余で取り、どの値も受け付ける
    #[must_use]
    #[flux_rs::spec(fn(Width, u8, bool) -> RegRef)]
    pub const fn from_bits(width: Width, bits: u8, rex: bool) -> RegRef {
        match (width, rex, bits % 16) {
            (Width::W8, false, 4) => RegRef::High(ByteHigh::Ah),
            (Width::W8, false, 5) => RegRef::High(ByteHigh::Ch),
            (Width::W8, false, 6) => RegRef::High(ByteHigh::Dh),
            (Width::W8, false, 7) => RegRef::High(ByteHigh::Bh),
            _ => RegRef::Low(Reg::from_bits(bits)),
        }
    }
}

/// `value` が 48 ビットの正準の番地 (ビット 47 から 63 が全て同じ) か。
///
/// # 契約
/// - 後: ビット 47 を符号として広げた値が `value` と同じなら `true` @test(canonical_addresses_end_at_bit_47)
///
/// 篩型で絞らない: 番地は全てのビットの並びで、戻り値は真偽
#[must_use]
#[flux_rs::spec(fn(u64) -> bool)]
pub const fn canonical(value: u64) -> bool {
    const TOP: u64 = 1 << 47;
    const LOW: u64 = 0xFFFF_FFFF_FFFF;
    ((value & LOW) ^ TOP).wrapping_sub(TOP) == value
}

/// 一つのスレッドの CPU の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    /// 番号の順の XMM レジスタ (小さい順のバイトの 128 ビットの値)。
    xmm: [u128; 16],
    /// SSE の制御と状態のレジスタ。
    pub mxcsr: Mxcsr,
    /// x87 の状態 (FIP・FDP は下の 32 ビット)。
    pub fpu: Fpu,
    /// FIP・FDP の上の 32 ビット。
    pub fpu_high: High,
}

/// 汎用レジスタごとに一つの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bank<T>([T; 16]);

impl<T: Copy> Bank<T> {
    /// # 契約
    /// - 後: レジスタの番号の順の値 `values` を持つ組 @test(registers_follow_their_encoding)
    #[must_use]
    #[flux_rs::spec(fn([T; 16]) -> Bank<T>)]
    pub const fn new(values: [T; 16]) -> Bank<T> {
        Bank(values)
    }

    /// # 契約
    /// - 後: レジスタの番号の順の値 @test(registers_follow_their_encoding)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> [T; 16])]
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
    /// - 変える: self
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    /// - 後: 汎用レジスタ・基底・XMM レジスタが 0、RIP が `rip`、フラグと MXCSR が初期値、x87 が FNINIT の後の状態 @test(registers_follow_their_encoding)
    ///
    /// 篩型で絞らない: どの番地からでも始めうる
    #[must_use]
    #[flux_rs::spec(fn(u64) -> Cpu)]
    pub const fn new(rip: u64) -> Cpu {
        Cpu { regs: Bank::new([0; 16]), rip, flags: Flags::INITIAL, fs_base: 0, gs_base: 0, xmm: [0; 16], mxcsr: Mxcsr::INIT, fpu: Fpu::INIT, fpu_high: High::ZERO }
    }

    /// レジスタの 64 ビットの値。
    ///
    /// # 契約
    /// - 後: `reg` の値 @test(registers_follow_their_encoding)
    ///
    /// 篩型で絞らない: レジスタの値は全てのビットの並び
    #[must_use]
    #[flux_rs::spec(fn(&Self, Reg) -> u64)]
    pub const fn reg(&self, reg: Reg) -> u64 {
        self.regs.get(reg)
    }

    /// レジスタの 64 ビットの値を書く。
    ///
    /// # 契約
    /// - 後: `reg` が `value`、他は同じ @test(registers_follow_their_encoding)
    /// - 変える: self.regs
    ///
    /// 篩型で絞らない: レジスタの値は全てのビットの並び
    #[flux_rs::spec(fn(&mut Self, Reg, u64))]
    pub const fn set_reg(&mut self, reg: Reg, value: u64) {
        self.regs.set(reg, value);
    }

    /// XMM レジスタの値。
    ///
    /// # 契約
    /// - 後: `reg` の値 @test(registers_follow_their_encoding)
    ///
    /// 篩型で絞らない: XMM の値は全てのビットの並び
    #[must_use]
    #[flux_rs::spec(fn(&Self, XmmReg) -> u128)]
    pub fn xmm(&self, reg: XmmReg) -> u128 {
        self.xmm.get(usize::from(reg.0)).copied().unwrap_or(0)
    }

    /// XMM レジスタの値を書く。
    ///
    /// # 契約
    /// - 後: `reg` が `value`、他は同じ @test(registers_follow_their_encoding)
    /// - 変える: self.xmm
    ///
    /// 篩型で絞らない: XMM の値は全てのビットの並び
    #[flux_rs::spec(fn(&mut Self, XmmReg, u128))]
    pub fn set_xmm(&mut self, reg: XmmReg, value: u128) {
        if let Some(slot) = self.xmm.get_mut(usize::from(reg.0)) {
            *slot = value;
        }
    }

    /// 幅 `width` のレジスタの部分の値 (上は 0)。
    ///
    /// # 契約
    /// - 後: 下の部分なら下の `width` のビット、上位のバイトならビット 8 から 15 @test(writes_keep_or_clear_the_upper_bits)
    ///
    /// 篩型で絞らない: レジスタの値は全てのビットの並び
    #[must_use]
    #[flux_rs::spec(fn(&Self, Width, RegRef) -> u64)]
    pub const fn part(&self, width: Width, reg: RegRef) -> u64 {
        match reg {
            RegRef::Low(reg) => self.reg(reg) & width.mask(),
            RegRef::High(high) => (self.reg(high.owner()) >> 8) & 0xFF,
        }
    }

    /// 幅 `width` のレジスタの部分へ書く。32 ビットの書き込みは上の 32 ビットを 0 にし、8・16 ビットの書き込みは
    /// 他のビットを保つ。
    ///
    /// # 契約
    /// - 後: 部分が `value` の下の `width` のビット。幅が 32 なら上の 32 ビットは 0、8・16 なら他のビットは同じ @test(writes_keep_or_clear_the_upper_bits)
    /// - 変える: self.regs
    ///
    /// 篩型で絞らない: レジスタの値は全てのビットの並び
    #[flux_rs::spec(fn(&mut Self, Width, RegRef, u64))]
    pub const fn set_part(&mut self, width: Width, reg: RegRef, value: u64) {
        let value = value & width.mask();
        match reg {
            RegRef::Low(reg) => {
                let kept = match width {
                    Width::W8 | Width::W16 => self.reg(reg) & !width.mask(),
                    Width::W32 | Width::W64 => 0,
                };
                self.set_reg(reg, kept | value);
            }
            RegRef::High(high) => {
                let kept = self.reg(high.owner()) & !0xFF00;
                self.set_reg(high.owner(), kept | ((value & 0xFF) << 8));
            }
        }
    }
}

/// `width` が 32 ビットまでなら sake-cpu の同じ幅。
///
/// # 契約
/// - 拒む: 64 ビットなら `None`
/// - 後: 同じビット数の幅
pub(crate) const fn narrow(width: Width) -> Option<sake_cpu::Width> {
    match width {
        Width::W8 => Some(sake_cpu::Width::W8),
        Width::W16 => Some(sake_cpu::Width::W16),
        Width::W32 => Some(sake_cpu::Width::W32),
        Width::W64 => None,
    }
}

/// # 契約
/// - 後: `value` の上の 32 ビット
///
/// 篩型で絞らない: 番地は全てのビットの並び
#[flux_rs::spec(fn(u64) -> u32)]
pub(crate) const fn high32(value: u64) -> u32 {
    low32(value >> 32)
}

/// 64 ビットの値の、下と上の 32 ビット。
///
/// # 契約
/// - 後: (下の 32 ビット、上の 32 ビット)
///
/// 篩型で絞らない: 値は全てのビットの並び
#[flux_rs::spec(fn(u64) -> (u32, u32))]
pub(crate) const fn halves(value: u64) -> (u32, u32) {
    (low32(value), low32(value >> 32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_cut_and_extend() {
        for (width, bits, mask, sign, minus) in [
            (Width::W8, 8, 0xFF, 0x80, 0xFFFF_FFFF_FFFF_FF80),
            (Width::W16, 16, 0xFFFF, 0x8000, 0xFFFF_FFFF_FFFF_8000),
            (Width::W32, 32, 0xFFFF_FFFF, 0x8000_0000, 0xFFFF_FFFF_8000_0000),
            (Width::W64, 64, u64::MAX, 1 << 63, 1 << 63),
        ] {
            assert_eq!((width.bits(), u32::from(width.bytes()) * 8, width.mask(), width.sign()), (bits, bits, mask, sign));
            assert_eq!(width.sign_extend(sign), minus);
            assert_eq!(width.sign_extend(sign - 1), sign - 1);
            assert_eq!(width.sign_extend(u64::MAX), u64::MAX);
        }
    }

    #[test]
    fn registers_follow_their_encoding() {
        let mut cpu = Cpu::new(0x40_0000);
        assert_eq!((cpu.rip, cpu.fs_base, cpu.gs_base, cpu.flags), (0x40_0000, 0, 0, Flags::INITIAL));
        for (bits, reg) in (0u8..).zip(Reg::ALL) {
            assert_eq!(Reg::from_bits(bits), reg);
            assert_eq!(Reg::from_bits(bits + 16), reg);
            assert_eq!((cpu.reg(reg), reg.number()), (0, bits));
            assert_eq!((reg.low(), XmmReg::from_bits(bits).low()), (bits % 8, bits % 8));
            cpu.set_reg(reg, 0x0102_0304_0506_0700 + u64::from(bits));
        }
        for (value, reg) in (0x0102_0304_0506_0700..).zip(Reg::ALL) {
            assert_eq!(cpu.reg(reg), value);
        }
        for bits in 0u8..16 {
            assert_eq!(XmmReg::from_bits(bits + 16), XmmReg::from_bits(bits));
            assert_eq!(cpu.xmm(XmmReg::from_bits(bits)), 0);
            assert_eq!((XmmReg::ALL[usize::from(bits)], XmmReg::from_bits(bits).number()), (XmmReg::from_bits(bits), bits));
            cpu.set_xmm(XmmReg::from_bits(bits), u128::from(bits) << 100 | 7);
        }
        for bits in 0u8..16 {
            assert_eq!(cpu.xmm(XmmReg::from_bits(bits)), u128::from(bits) << 100 | 7);
        }
        assert_eq!(cpu.mxcsr, Mxcsr::INIT);
    }

    #[test]
    fn high_bytes_need_no_rex() {
        for (bits, high, owner) in [(4, ByteHigh::Ah, Reg::Rax), (5, ByteHigh::Ch, Reg::Rcx), (6, ByteHigh::Dh, Reg::Rdx), (7, ByteHigh::Bh, Reg::Rbx)] {
            assert_eq!(high.owner(), owner);
            assert_eq!(RegRef::from_bits(Width::W8, bits, false), RegRef::High(high));
            assert_eq!(RegRef::from_bits(Width::W8, bits, true), RegRef::Low(Reg::from_bits(bits)));
            assert_eq!(RegRef::from_bits(Width::W16, bits, false), RegRef::Low(Reg::from_bits(bits)));
        }
    }

    #[test]
    fn writes_keep_or_clear_the_upper_bits() {
        const OLD: u64 = 0x1122_3344_5566_7788;
        for (width, reg, part, new) in [
            (Width::W8, RegRef::Low(Reg::Rax), 0x88, 0x1122_3344_5566_77FE),
            (Width::W8, RegRef::High(ByteHigh::Ah), 0x77, 0x1122_3344_5566_FE88),
            (Width::W16, RegRef::Low(Reg::Rax), 0x7788, 0x1122_3344_5566_BCFE),
            (Width::W32, RegRef::Low(Reg::Rax), 0x5566_7788, 0x5678_BCFE),
            (Width::W64, RegRef::Low(Reg::Rax), OLD, 0xAAAA_1234_5678_BCFE),
        ] {
            let mut cpu = Cpu::new(0);
            cpu.set_reg(Reg::Rax, OLD);
            assert_eq!(cpu.part(width, reg), part);
            cpu.set_part(width, reg, 0xAAAA_1234_5678_BCFE);
            assert_eq!(cpu.reg(Reg::Rax), new, "{width:?} {reg:?}");
        }
    }

    #[test]
    fn canonical_addresses_end_at_bit_47() {
        for (value, want) in [
            (0, true),
            (0x7FFF_FFFF_FFFF, true),
            (0x8000_0000_0000, false),
            (0xFFFF_7FFF_FFFF_FFFF, false),
            (0xFFFF_8000_0000_0000, true),
            (u64::MAX, true),
        ] {
            assert_eq!(canonical(value), want, "{value:#x}");
        }
    }
}
