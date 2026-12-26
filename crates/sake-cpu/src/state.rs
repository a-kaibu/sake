//! CPU の状態: レジスタ、フラグ、オペランドの幅。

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
    ///
    /// 篩型で絞らない: 命令の生の番号なので、どのバイトも受け取って下位のビットを読む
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

/// 書き換えるビットと、その値 (`mask` の外の `value` は使わない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Masked<T> {
    /// 書き換えるビット。
    pub mask: T,
    /// 書き換えた後の値。
    pub value: T,
}

/// EFLAGS。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
#[save(through = u32)]
pub struct Flags(u32);

impl From<&Flags> for u32 {
    fn from(flags: &Flags) -> u32 {
        flags.0
    }
}

/// 常に 1 のビットが 0 の値を拒む (保存から読むときの確かめ)。
impl TryFrom<u32> for Flags {
    type Error = u32;

    fn try_from(bits: u32) -> Result<Flags, u32> {
        let flags = Flags::from_bits(bits);
        if flags.0 == bits { Ok(flags) } else { Err(bits) }
    }
}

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
    /// 入出力の特権の段 (IOPL、2 ビット)。
    pub const IOPL: u32 = 3 << 12;
    /// 入れ子のタスク (NT)。
    pub const NT: u32 = 1 << 14;
    /// 演算の結果を表す 6 つのフラグ。
    pub const STATUS: u32 = Flags::CF | Flags::PF | Flags::AF | Flags::ZF | Flags::SF | Flags::OF;
    /// LAHF・SAHF が AH と移すフラグ。
    pub const LAHF: u32 = Flags::SF | Flags::ZF | Flags::AF | Flags::PF | Flags::CF;
    /// 常に 1 のビット。
    const FIXED: u32 = 1 << 1;
    /// `POPFD` が利用者のコードから変えられるビット (状態、TF、DF、NT、AC、ID)。
    const POPF: u32 = Flags::STATUS | Flags::TF | Flags::DF | (1 << 14) | (1 << 18) | (1 << 21);
    /// `PUSHFD` が見せないビット (RF、VM)。
    const HIDDEN: u32 = (1 << 16) | (1 << 17);

    /// スレッドを始めるときの値 (割り込み許可だけが立つ)。
    pub const INITIAL: Flags = Flags(Flags::FIXED | Flags::IF);

    /// 数値から作る。常に 1 のビットは立てる。
    ///
    /// # 契約
    /// - 後: `bits` に常に 1 のビット 1 を立てたフラグ @test(registers_parts_and_flags_read_back_what_was_written)
    ///
    /// 篩型で絞らない: 生のフラグのビット列なので、どの 32 ビットも受け取る
    #[must_use]
    pub const fn from_bits(bits: u32) -> Flags {
        Flags(bits | Flags::FIXED)
    }

    /// 数値。
    ///
    /// # 契約
    /// - 後: フラグの数値 @test(registers_parts_and_flags_read_back_what_was_written)
    ///
    /// 篩型で絞らない: フラグはビットごとに独立で、数値としての範囲に意味は無い
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// `mask` のビットがどれか立っているか。
    ///
    /// # 契約
    /// - 後: `mask` のビットのどれかが立っていれば `true` @test(registers_parts_and_flags_read_back_what_was_written)
    ///
    /// 篩型で絞らない: 問い合わせるビットの組合せは任意
    #[must_use]
    pub const fn any(self, mask: u32) -> bool {
        self.0 & mask != 0
    }

    /// `mask` のビットを `value` の同じビットで置き換えたもの。
    ///
    /// # 契約
    /// - 後: `mask` のビットを `value` の同じビットで置き換え、他は同じフラグ @test(registers_parts_and_flags_read_back_what_was_written)
    ///
    /// 篩型で絞らない: ビットの組合せと値は任意
    #[must_use]
    pub const fn with(self, Masked { mask, value }: Masked<u32>) -> Flags {
        Flags((self.0 & !mask) | (value & mask))
    }

    /// `POPFD` が読んだ値を反映したもの。利用者のコードから変えられないビットは保つ。
    ///
    /// # 契約
    /// - 後: POPFD が変えられるビット (状態、TF、DF、NT、AC、ID) を `value` のものにし、他は保ったフラグ @test(registers_parts_and_flags_read_back_what_was_written)
    ///
    /// 篩型で絞らない: スタックから戻すビット列は任意
    #[must_use]
    pub const fn popped(self, value: u32) -> Flags {
        self.with(Masked { mask: Flags::POPF, value })
    }

    /// `POPFW` が読んだ 16 ビット `value` の上に、今の上の 16 ビットを継いだ値 ([`Flags::popped`] へ渡す)。
    ///
    /// # 契約
    /// - 後: 下の 16 ビットは `value`、上の 16 ビットは今のフラグ @test(registers_parts_and_flags_read_back_what_was_written)
    ///
    /// 篩型で絞らない: スタックから戻すビット列は任意
    #[must_use]
    pub const fn word_popped(self, value: u32) -> u32 {
        (self.0 & 0xFFFF_0000) | (value & 0xFFFF)
    }

    /// `PUSHFD` が積む値。
    ///
    /// # 契約
    /// - 後: PUSHFD が積む値 (RF と VM を落とした数値) @test(registers_parts_and_flags_read_back_what_was_written)
    ///
    /// 篩型で絞らない: フラグはビットごとに独立で、数値としての範囲に意味は無い
    #[must_use]
    pub const fn pushed(self) -> u32 {
        self.0 & !Flags::HIDDEN
    }
}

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
    ///
    /// 篩型で絞らない: どの 32 ビットの番地からでも始めうる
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
    /// - 変える: self.fpu, self.sse
    /// - 失敗: 何も変えない @test(a_saved_context_restores_the_same_fpu)
    ///
    /// 篩型で絞らない: FXSAVE の像のバイト列は任意 (予約ビットは ReservedMxcsr として拒む)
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
    ///
    /// 篩型で絞らない: どの 32 ビットの番地からでも始めうる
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
    ///
    /// 篩型で絞らない: レジスタの値はどの 32 ビットもありうる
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
    /// - 変える: self.eax, self.ecx, self.edx, self.ebx, self.esp, self.ebp, self.esi, self.edi
    ///
    /// 篩型で絞らない: レジスタへはどの 32 ビットも書きうる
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの 32 ビットも受け取り、書く部分に入る下位だけを使う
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
mod tests {
    use super::*;

    /// 符号の拡張と部分の読み出しは、全ての 8 ビットと代表の 16 ビットの値と、上位のどのビットでも、符号つき
    /// の整数の変換・ビットのずらしと同じ。
    #[test]
    fn sign_extension_and_parts_match_integer_conversions() {
        for high in [0u32, 0x1234_5600, 0xFFFF_FF00] {
            for byte in 0..=u8::MAX {
                let value = high | u32::from(byte);
                assert_eq!(Width::W8.sign_extend(value), i32::from(i8::from_le_bytes([byte])).cast_unsigned(), "{value:#x}");
            }
        }
        for word in (0..=u16::MAX).step_by(97).chain([0x7FFF, 0x8000, 0xFFFF]) {
            for high in [0u32, 0xABCD_0000] {
                let value = high | u32::from(word);
                assert_eq!(Width::W16.sign_extend(value), i32::from(i16::from_le_bytes(word.to_le_bytes())).cast_unsigned(), "{value:#x}");
            }
        }
        let mut cpu = Cpu::new(0);
        for value in [0x1234_5678u32, 0xFFFF_FFFF, 0x8081_8283, 0, 0x00FF_00FF] {
            cpu.set_reg(Reg::Ecx, value);
            let part = |part| cpu.regs.part(RegRef { reg: Reg::Ecx, part });
            assert_eq!([part(Part::Low8), part(Part::High8), part(Part::Low16), part(Part::Full)], [value & 0xFF, (value >> 8) & 0xFF, value & 0xFFFF, value], "{value:#x}");
        }
    }

    #[test]
    fn registers_parts_and_flags_read_back_what_was_written() {
        let widths = [Width::W8, Width::W16, Width::W32];
        assert_eq!(widths.map(Width::bits), [8, 16, 32]);
        assert_eq!(widths.map(Width::bytes), [1, 2, 4]);
        assert_eq!(widths.map(Width::mask), [0xFF, 0xFFFF, 0xFFFF_FFFF]);
        assert_eq!(widths.map(Width::sign), [0x80, 0x8000, 0x8000_0000]);
        // 符号の広げ方は幅ごとに、正 (最上位が 0)・負 (最上位が 1)・境界と上位のゴミを広げる。
        for (value, extended) in [
            (0x1234_5680, [0xFFFF_FF80, 0x5680, 0x1234_5680]),
            (0x7F, [0x7F, 0x7F, 0x7F]),
            (0x80, [0xFFFF_FF80, 0x80, 0x80]),
            (0xFF, [0xFFFF_FFFF, 0xFF, 0xFF]),
            (0x7FFF, [0xFFFF_FFFF, 0x7FFF, 0x7FFF]),
            (0x8000, [0, 0xFFFF_8000, 0x8000]),
            (0xFFFF, [0xFFFF_FFFF, 0xFFFF_FFFF, 0xFFFF]),
            (0xABCD_0000, [0, 0, 0xABCD_0000]),
        ] {
            assert_eq!(widths.map(|width| width.sign_extend(value)), extended, "{value:#x}");
        }
        for (at, reg) in Reg::ALL.into_iter().enumerate() {
            assert_eq!(Reg::from_bits(u8::try_from(at).unwrap() | 8), reg);
            assert_eq!(usize::try_from(reg.number()).unwrap(), at);
        }
        assert_eq!(RegRef::from_bits(Width::W8, 4), RegRef::AH);
        assert_eq!(RegRef::from_bits(Width::W8, 1), RegRef::low(Width::W8, Reg::Ecx));
        assert_eq!(RegRef::from_bits(Width::W16, 2), RegRef::low(Width::W16, Reg::Edx));
        assert_eq!(RegRef::from_bits(Width::W32, 7), RegRef::full(Reg::Edi));
        assert_eq!(widths.map(RegRef::accumulator), [RegRef::low(Width::W8, Reg::Eax), RegRef::low(Width::W16, Reg::Eax), RegRef::full(Reg::Eax)]);
        assert_eq!(widths.map(RegRef::accumulator_high), [RegRef::AH, RegRef::low(Width::W16, Reg::Edx), RegRef::full(Reg::Edx)]);

        let mut cpu = Cpu::new(0x40_1000);
        assert_eq!((cpu.eip, cpu.flags, cpu.fpu, cpu.reg(Reg::Eax)), (0x40_1000, Flags::INITIAL, crate::fpu::Fpu::INIT, 0));
        assert_eq!(Regs::new(7), Regs { eip: 7, ..cpu.regs });
        for reg in Reg::ALL {
            cpu.set_reg(reg, 0x1122_3344 ^ reg.number());
        }
        for reg in Reg::ALL {
            assert_eq!(cpu.reg(reg), 0x1122_3344 ^ reg.number());
        }
        cpu.set_part(RegRef::AH, 0xAB);
        cpu.set_part(RegRef::low(Width::W8, Reg::Eax), 0xCD);
        assert_eq!((cpu.reg(Reg::Eax), cpu.part(RegRef::AH), cpu.part(RegRef::low(Width::W16, Reg::Eax))), (0x1122_ABCD, 0xAB, 0xABCD));
        // 部分の読み出しは上位を落とす。
        assert_eq!(cpu.part(RegRef::low(Width::W8, Reg::Eax)), 0xCD);
        cpu.set_reg(Reg::Ebx, 0x1234_5678);
        assert_eq!((cpu.part(RegRef::low(Width::W8, Reg::Ebx)), cpu.part(RegRef { reg: Reg::Ebx, part: Part::High8 }), cpu.part(RegRef::low(Width::W16, Reg::Ebx)), cpu.part(RegRef::full(Reg::Ebx))), (0x78, 0x56, 0x5678, 0x1234_5678));
        cpu.set_part(RegRef::low(Width::W16, Reg::Ecx), 0xFFFF_0001);
        assert_eq!(cpu.reg(Reg::Ecx), 0x1122_0001);
        cpu.set_part(RegRef::full(Reg::Edx), 5);
        assert_eq!((cpu.part(RegRef::full(Reg::Edx)), cpu.reg(Reg::Ebx)), (5, 0x1234_5678));

        let flags = Flags::from_bits(Flags::CF | (1 << 16) | Flags::IF);
        assert_eq!(flags.bits(), Flags::CF | (1 << 1) | (1 << 16) | Flags::IF);
        assert!(flags.any(Flags::CF | Flags::ZF) && !flags.any(Flags::ZF));
        assert_eq!(flags.with(Masked { mask: Flags::CF | Flags::ZF, value: Flags::ZF }).bits(), Flags::ZF | (1 << 1) | (1 << 16) | Flags::IF);
        assert_eq!(flags.pushed(), Flags::CF | (1 << 1) | Flags::IF);
        // POPFD は IF を変えない。
        assert_eq!(flags.popped(Flags::DF).bits(), Flags::DF | (1 << 1) | (1 << 16) | Flags::IF);
        assert_eq!(flags.word_popped(0xFFFF_0040), (1 << 16) | 0x0040);
    }
}
