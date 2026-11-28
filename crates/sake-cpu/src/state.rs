//! CPU の状態: レジスタ、フラグ、オペランドの幅。

/// オペランドの幅。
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
    #[must_use]
    pub const fn bytes(self) -> u32 {
        match self {
            Width::W8 => 1,
            Width::W16 => 2,
            Width::W32 => 4,
        }
    }

    /// 値の入るビットが 1 のマスク。
    #[must_use]
    pub const fn mask(self) -> u32 {
        match self {
            Width::W8 => 0xFF,
            Width::W16 => 0xFFFF,
            Width::W32 => 0xFFFF_FFFF,
        }
    }

    /// 符号ビットだけが 1 のマスク。
    #[must_use]
    pub const fn sign(self) -> u32 {
        match self {
            Width::W8 => 0x80,
            Width::W16 => 0x8000,
            Width::W32 => 0x8000_0000,
        }
    }

    /// `value` の下位をこの幅の符号つき整数として 32 ビットへ広げる。
    #[must_use]
    pub const fn sign_extend(self, value: u32) -> u32 {
        let value = value & self.mask();
        if value & self.sign() == 0 { value } else { value | !self.mask() }
    }
}

/// 32 ビットの汎用レジスタ。命令の中の 3 ビットの番号の順。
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

    /// 命令の中の番号の下位 3 ビットから決める。
    #[must_use]
    pub const fn from_bits(bits: u8) -> Reg {
        match bits & 7 {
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
    #[must_use]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegRef {
    /// レジスタ。
    pub reg: Reg,
    /// 使う部分。
    pub part: Part,
}

impl RegRef {
    /// AH。
    pub const AH: RegRef = RegRef { reg: Reg::Eax, part: Part::High8 };

    /// 幅と、命令の中の 3 ビットの番号から決める。8 ビットでは 4 から 7 が AH・CH・DH・BH になる。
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
    #[must_use]
    pub const fn full(reg: Reg) -> RegRef {
        RegRef { reg, part: Part::Full }
    }

    /// `reg` の下位を幅 `width` で使う (AL・AX・EAX など)。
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
    #[must_use]
    pub const fn accumulator(width: Width) -> RegRef {
        RegRef::low(width, Reg::Eax)
    }

    /// 掛け算・割り算の上位の半分が入る場所 (AH・DX・EDX)。
    #[must_use]
    pub const fn accumulator_high(width: Width) -> RegRef {
        match width {
            Width::W8 => RegRef::AH,
            Width::W16 | Width::W32 => RegRef::low(width, Reg::Edx),
        }
    }
}

/// EFLAGS。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flags(u32);

impl Flags {
    /// キャリー。
    pub const CF: u32 = 1 << 0;
    /// パリティ (結果の下位 8 ビットの 1 の数が偶数)。
    pub const PF: u32 = 1 << 2;
    /// 補助キャリー (ビット 3 からの桁上がり)。
    pub const AF: u32 = 1 << 4;
    /// ゼロ。
    pub const ZF: u32 = 1 << 6;
    /// 符号。
    pub const SF: u32 = 1 << 7;
    /// 一命令ごとのトラップ。
    pub const TF: u32 = 1 << 8;
    /// 割り込みの許可。利用者のコードからは変えられない。
    pub const IF: u32 = 1 << 9;
    /// 文字列命令の向き (1 で下向き)。
    pub const DF: u32 = 1 << 10;
    /// オーバーフロー。
    pub const OF: u32 = 1 << 11;
    /// 演算の結果を表す 6 つのフラグ。
    pub const STATUS: u32 = Flags::CF | Flags::PF | Flags::AF | Flags::ZF | Flags::SF | Flags::OF;
    /// LAHF・SAHF が AH と移すフラグ。
    pub const LAHF: u32 = Flags::SF | Flags::ZF | Flags::AF | Flags::PF | Flags::CF;
    /// 常に 1 のビット。
    const FIXED: u32 = 1 << 1;
    /// `POPFD` が利用者のコードから変えられるビット (状態、TF、DF、AC、ID)。
    const POPF: u32 = Flags::STATUS | Flags::TF | Flags::DF | (1 << 18) | (1 << 21);
    /// `PUSHFD` が見せないビット (RF、VM)。
    const HIDDEN: u32 = (1 << 16) | (1 << 17);

    /// スレッドを始めるときの値 (割り込み許可だけが立つ)。
    pub const INITIAL: Flags = Flags(Flags::FIXED | Flags::IF);

    /// 数値から作る。常に 1 のビットは立てる。
    #[must_use]
    pub const fn from_bits(bits: u32) -> Flags {
        Flags(bits | Flags::FIXED)
    }

    /// 数値。
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// `mask` のビットがどれか立っているか。
    #[must_use]
    pub const fn any(self, mask: u32) -> bool {
        self.0 & mask != 0
    }

    /// `mask` のビットを `value` の同じビットで置き換えたもの。
    #[must_use]
    pub const fn with(self, mask: u32, value: u32) -> Flags {
        Flags((self.0 & !mask) | (value & mask))
    }

    /// `POPFD` が読んだ値を反映したもの。利用者のコードから変えられないビットは保つ。
    #[must_use]
    pub const fn popped(self, value: u32) -> Flags {
        self.with(Flags::POPF, value)
    }

    /// `PUSHFD` が積む値。
    #[must_use]
    pub const fn pushed(self) -> u32 {
        self.0 & !Flags::HIDDEN
    }
}

/// 一つのスレッドの CPU の状態: 整数の部分 ([`Regs`]、`Deref` で直に触れる) と x87 の状態。
///
/// 一つの命令は整数の部分の写しの上で実行し、成功したら書き戻す。x87 の状態は x87 の命令の
/// ときだけ写す (毎命令の写しを小さく保つ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cpu {
    /// 整数のレジスタ、EIP、フラグ、セグメントの基底。
    pub regs: Regs,
    /// x87 の状態。
    pub fpu: crate::fpu::Fpu,
}

impl Cpu {
    /// 全てのレジスタが 0 で、`eip` から始まる状態 (x87 は FNINIT の後の状態)。
    #[must_use]
    pub const fn new(eip: u32) -> Cpu {
        Cpu { regs: Regs::new(eip), fpu: crate::fpu::Fpu::INIT }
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Regs {
    eax: u32,
    ecx: u32,
    edx: u32,
    ebx: u32,
    esp: u32,
    ebp: u32,
    esi: u32,
    edi: u32,
    /// 次に実行する命令のアドレス。
    pub eip: u32,
    /// EFLAGS。
    pub flags: Flags,
    /// FS セグメントの基底 (スレッドごとの領域を指す)。
    pub fs_base: u32,
    /// GS セグメントの基底。
    pub gs_base: u32,
}

impl Regs {
    /// 全てのレジスタが 0 で、`eip` から始まる状態。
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
    #[must_use]
    pub const fn part(&self, at: RegRef) -> u32 {
        let value = self.reg(at.reg);
        match at.part {
            Part::Low8 => value & 0xFF,
            Part::High8 => (value >> 8) & 0xFF,
            Part::Low16 => value & 0xFFFF,
            Part::Full => value,
        }
    }

    /// レジスタの一部を書く。他の部分は変えない。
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
