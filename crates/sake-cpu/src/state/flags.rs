//! EFLAGS の値。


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
    /// 次の命令では、実行のブレークポイントを調べない (RF)。
    pub const RF: u32 = 1 << 16;
    /// 演算の結果を表す 6 つのフラグ。
    pub const STATUS: u32 = Flags::CF | Flags::PF | Flags::AF | Flags::ZF | Flags::SF | Flags::OF;
    /// LAHF・SAHF が AH と移すフラグ。
    pub const LAHF: u32 = Flags::SF | Flags::ZF | Flags::AF | Flags::PF | Flags::CF;
    /// 常に 1 のビット。
    pub(super) const FIXED: u32 = 1 << 1;
    /// `POPFD` が利用者のコードから変えられるビット (状態、TF、DF、NT、AC、ID)。
    pub(super) const POPF: u32 = Flags::STATUS | Flags::TF | Flags::DF | (1 << 14) | (1 << 18) | (1 << 21);
    /// `PUSHFD` が見せないビット (RF、VM)。
    pub(super) const HIDDEN: u32 = (1 << 16) | (1 << 17);

    /// スレッドを始めるときの値 (割り込み許可だけが立つ)。
    pub const INITIAL: Flags = Flags(Flags::FIXED | Flags::IF);

    /// 数値から作る。常に 1 のビットは立てる。
    ///
    /// # 契約
    /// - 後: `bits` に常に 1 のビット 1 を立てたフラグ @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    pub const fn from_bits(bits: u32) -> Flags {
        Flags(bits | Flags::FIXED)
    }

    /// 数値。
    ///
    /// # 契約
    /// - 後: フラグの数値 @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// `mask` のビットがどれか立っているか。
    ///
    /// # 契約
    /// - 後: `mask` のビットのどれかが立っていれば `true` @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    pub const fn any(self, mask: u32) -> bool {
        self.0 & mask != 0
    }

    /// `mask` のビットを `value` の同じビットで置き換えたもの。
    ///
    /// # 契約
    /// - 後: `mask` のビットを `value` の同じビットで置き換え、他は同じフラグ @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    pub const fn with(self, Masked { mask, value }: Masked<u32>) -> Flags {
        Flags((self.0 & !mask) | (value & mask))
    }

    /// `POPFD` が読んだ値を反映したもの。利用者のコードから変えられないビットは保つ。
    ///
    /// # 契約
    /// - 後: POPFD が変えられるビット (状態、TF、DF、NT、AC、ID) を `value` のものにし、他は保ったフラグ @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    pub const fn popped(self, value: u32) -> Flags {
        self.with(Masked { mask: Flags::POPF, value })
    }

    /// `POPFW` が読んだ 16 ビット `value` の上に、今の上の 16 ビットを継いだ値 ([`Flags::popped`] へ渡す)。
    ///
    /// # 契約
    /// - 後: 下の 16 ビットは `value`、上の 16 ビットは今のフラグ @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    pub const fn word_popped(self, value: u32) -> u32 {
        (self.0 & 0xFFFF_0000) | (value & 0xFFFF)
    }

    /// `PUSHFD` が積む値。
    ///
    /// # 契約
    /// - 後: PUSHFD が積む値 (RF と VM を落とした数値) @test(registers_parts_and_flags_read_back_what_was_written)
    #[must_use]
    pub const fn pushed(self) -> u32 {
        self.0 & !Flags::HIDDEN
    }
}
