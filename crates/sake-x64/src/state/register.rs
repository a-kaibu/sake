//! 汎用レジスタ・XMM レジスタ・上位 8 ビットのレジスタの名前。

use super::Width;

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
    #[must_use]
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
    #[must_use]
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
