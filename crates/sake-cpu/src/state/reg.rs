//! 幅と汎用レジスタの番号と部分。


/// オペランドの幅。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// 8 ビット。
    W8,
    /// 16 ビット。
    W16,
    /// 32 ビット。
    W32,
}

impl Width {
    /// ビット数 (8・16・32 のどれか。篩型で述べる)。
    ///
    /// # 契約
    /// - 後: 幅のビット数 (8・16・32) @flux @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32{v: v == 8 || v == 16 || v == 32})]
    pub const fn bits(self) -> u32 {
        match self {
            Width::W8 => 8,
            Width::W16 => 16,
            Width::W32 => 32,
        }
    }

    /// バイト数。
    ///
    /// # 契約
    /// - 後: 幅のバイト数 (1・2・4) @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    #[flux_rs::spec(fn(Self[@w]) -> u32[if w == Width::W8 { 1 } else if w == Width::W16 { 2 } else { 4 }])]
    pub const fn bytes(self) -> u32 {
        match self {
            Width::W8 => 1,
            Width::W16 => 2,
            Width::W32 => 4,
        }
    }

    /// 値の入るビットが 1 のマスク。
    ///
    /// # 契約
    /// - 後: 幅の下位のビットが全て 1 のマスク @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    #[flux_rs::spec(fn(Self[@w]) -> u32[if w == Width::W8 { 255 } else if w == Width::W16 { 65535 } else { 4294967295 }])]
    pub const fn mask(self) -> u32 {
        match self {
            Width::W8 => 0xFF,
            Width::W16 => 0xFFFF,
            Width::W32 => 0xFFFF_FFFF,
        }
    }

    /// 符号ビットだけが 1 のマスク。
    ///
    /// # 契約
    /// - 後: 幅の最上位のビットだけが 1 のマスク @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    #[flux_rs::spec(fn(Self[@w]) -> u32[if w == Width::W8 { 128 } else if w == Width::W16 { 32768 } else { 2147483648 }])]
    pub const fn sign(self) -> u32 {
        match self {
            Width::W8 => 0x80,
            Width::W16 => 0x8000,
            Width::W32 => 0x8000_0000,
        }
    }

    /// `value` の下位をこの幅の符号つき整数として 32 ビットへ広げる。
    ///
    /// # 契約
    /// - 後: `value` の下位をこの幅の符号つき整数として 32 ビットへ広げた値 @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    #[flux_rs::spec(fn(Self[@w], value: u32[@x]) -> u32[
        if w == Width::W8 {
            if x % 256 < 128 { x % 256 } else { x % 256 + 4294967040 }
        } else if w == Width::W16 {
            if x % 65536 < 32768 { x % 65536 } else { x % 65536 + 4294901760 }
        } else { x }
    ])]
    pub const fn sign_extend(self, value: u32) -> u32 {
        match self {
            Width::W8 => {
                let base = value % 256;
                if base < 128 { base } else { base + 0xFFFF_FF00 }
            }
            Width::W16 => {
                let base = value % 65_536;
                if base < 32_768 { base } else { base + 0xFFFF_0000 }
            }
            Width::W32 => value,
        }
    }
}

/// 命令の中の 3 ビットのレジスタ番号 (0 から 7)。ModRM の reg・r/m と SIB の欄はこの幅で、
/// 汎用レジスタと XMM レジスタの両方に使う。
#[flux_rs::alias(type RegBits = u8{v: v < 8})]
pub type RegBits = u8;

/// 32 ビットの汎用レジスタ。命令の中の 3 ビットの番号の順。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Reg {
    /// EAX
    Eax,
    /// ECX
    Ecx,
    /// EDX
    Edx,
    /// EBX
    Ebx,
    /// ESP
    Esp,
    /// EBP
    Ebp,
    /// ESI
    Esi,
    /// EDI
    Edi,
}

impl Reg {
    /// 全てのレジスタ。番号の順。
    pub const ALL: [Reg; 8] = [Reg::Eax, Reg::Ecx, Reg::Edx, Reg::Ebx, Reg::Esp, Reg::Ebp, Reg::Esi, Reg::Edi];

    /// PUSHA・PUSHAD が積んだレジスタの、低い番地からの順 (POPA・POPAD が下ろす順)。
    pub const STACKED: [Reg; 8] = [Reg::Edi, Reg::Esi, Reg::Ebp, Reg::Esp, Reg::Ebx, Reg::Edx, Reg::Ecx, Reg::Eax];

    /// 命令の中の番号の下位 3 ビットから決める。
    ///
    /// # 契約
    /// - 後: 番号の下位 3 ビットのレジスタ ([`Reg::ALL`] の中の位置) @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    #[flux_rs::spec(fn(bits: u8[@b]) -> Reg[
        if b % 8 == 0 { Reg::Eax } else if b % 8 == 1 { Reg::Ecx } else if b % 8 == 2 { Reg::Edx } else if b % 8 == 3 { Reg::Ebx }
        else if b % 8 == 4 { Reg::Esp } else if b % 8 == 5 { Reg::Ebp } else if b % 8 == 6 { Reg::Esi } else { Reg::Edi }
    ])]
    pub const fn from_bits(bits: u8) -> Reg {
        match bits % 8 {
            0 => Reg::Eax,
            1 => Reg::Ecx,
            2 => Reg::Edx,
            3 => Reg::Ebx,
            4 => Reg::Esp,
            5 => Reg::Ebp,
            6 => Reg::Esi,
            _ => Reg::Edi,
        }
    }

    /// 命令の中の番号 ([`Reg::ALL`] の中の位置。`from_bits` の逆)。
    ///
    /// # 契約
    /// - 後: [`Reg::ALL`] の中の位置。`from_bits` の逆 @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32{v: v < 8})]
    pub const fn number(self) -> u32 {
        match self {
            Reg::Eax => 0,
            Reg::Ecx => 1,
            Reg::Edx => 2,
            Reg::Ebx => 3,
            Reg::Esp => 4,
            Reg::Ebp => 5,
            Reg::Esi => 6,
            Reg::Edi => 7,
        }
    }
}

/// レジスタのうち、オペランドとして使う部分。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// 下位 8 ビット (AL など)。
    Low8,
    /// ビット 8 から 15 (AH など)。EAX・ECX・EDX・EBX にだけある。
    High8,
    /// 下位 16 ビット。
    Low16,
    /// 全体。
    Full,
}

/// オペランドとしてのレジスタ。
#[flux_rs::refined_by(reg: Reg, part: Part)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegRef {
    /// レジスタ。
    #[flux_rs::field(Reg[reg])]
    pub reg: Reg,
    /// 使う部分。
    #[flux_rs::field(Part[part])]
    pub part: Part,
}

impl RegRef {
    /// AH。
    pub const AH: RegRef = RegRef { reg: Reg::Eax, part: Part::High8 };

    /// 幅と、命令の中の 3 ビットの番号から決める。8 ビットでは 4 から 7 が AH・CH・DH・BH になる。
    ///
    /// # 契約
    /// - 後: 幅 `width` と番号 `bits` のオペランド。8 ビットでは 0 から 3 が下位 8 ビット、4 から 7 が EAX から EBX のビット 8 から 15 @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    pub const fn from_bits(width: Width, bits: u8) -> RegRef {
        match width {
            Width::W8 if bits & 4 == 0 => RegRef { reg: Reg::from_bits(bits), part: Part::Low8 },
            Width::W8 => RegRef { reg: Reg::from_bits(bits & 3), part: Part::High8 },
            Width::W16 => RegRef { reg: Reg::from_bits(bits), part: Part::Low16 },
            Width::W32 => RegRef { reg: Reg::from_bits(bits), part: Part::Full },
        }
    }

    /// レジスタ全体。
    ///
    /// # 契約
    /// - 後: `reg` の全体 @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    pub const fn full(reg: Reg) -> RegRef {
        RegRef { reg, part: Part::Full }
    }

    /// `reg` の下位を幅 `width` で使う (AL・AX・EAX など)。
    ///
    /// # 契約
    /// - 後: `reg` の下位の `width` の部分 @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    pub const fn low(width: Width, reg: Reg) -> RegRef {
        let part = match width {
            Width::W8 => Part::Low8,
            Width::W16 => Part::Low16,
            Width::W32 => Part::Full,
        };
        RegRef { reg, part }
    }

    /// 累算器 (AL・AX・EAX)。
    ///
    /// # 契約
    /// - 後: 幅 `width` の累算器 (AL・AX・EAX) @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    pub const fn accumulator(width: Width) -> RegRef {
        RegRef::low(width, Reg::Eax)
    }

    /// 掛け算・割り算の上位の半分が入る場所 (AH・DX・EDX)。
    ///
    /// # 契約
    /// - 後: 幅 `width` の掛け算・割り算の上位の半分 (AH・DX・EDX) @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    pub const fn accumulator_high(width: Width) -> RegRef {
        match width {
            Width::W8 => RegRef::AH,
            Width::W16 | Width::W32 => RegRef::low(width, Reg::Edx),
        }
    }
}
