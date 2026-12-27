//! 例外の旗と、精度と丸めと整数の幅の指定。


/// 起きた例外 (状態語のビット 0 から 5 と同じ並び)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Exceptions(u16);

impl Exceptions {
    /// 何も起きていない。
    pub const NONE: Exceptions = Exceptions(0);
    /// 無効な演算 (IE)。
    pub const INVALID: Exceptions = Exceptions(0x01);
    /// 非正規化数のオペランド (DE)。
    pub const DENORMAL: Exceptions = Exceptions(0x02);
    /// 0 による除算 (ZE)。
    pub const ZERO_DIVIDE: Exceptions = Exceptions(0x04);
    /// 上位桁あふれ (OE)。
    pub const OVERFLOW: Exceptions = Exceptions(0x08);
    /// 下位桁あふれ (UE)。
    pub const UNDERFLOW: Exceptions = Exceptions(0x10);
    /// 不正確な結果 (PE)。
    pub const PRECISION: Exceptions = Exceptions(0x20);

    /// 状態語の並びのビット。
    ///
    /// # 契約
    /// - 後: 状態語の並び (ビット 0 から 5) のビット @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// 状態語の並びのビットから (下位 6 ビットだけを見る)。
    ///
    /// # 契約
    /// - 後: `bits` の下位 6 ビットの例外。上のビットは捨てる @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    pub const fn from_bits(bits: u16) -> Exceptions {
        Exceptions(bits & 0x3F)
    }

    /// DE を除いた例外。FST・FIST は非正規化数を知らせない (Intel SDM の例外の表に #D が無い。実機で確かめた)。
    ///
    /// # 契約
    /// - 後: DE だけを除いた並び @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    pub const fn without_denormal(self) -> Exceptions {
        Exceptions(self.0 & !Exceptions::DENORMAL.0)
    }

    /// 値を浮動小数点の形でメモリへ書く変換 (FST m32・m64) が、制御語 `control` のもとで起こす例外。`denormal` は、結果が 0 でない
    /// 非正規化数か。下位桁あふれは、隠していなければ不正確でなくても起きる (Intel SDM 8.5.5)。
    ///
    /// # 契約
    /// - 前: 変換の例外と `denormal` は、同じ変換のもの @caller
    /// - 後: DE を除き、下位桁あふれを隠していなければ、非正規化数の結果に下位桁あふれを足した並び @test(x87_unmasked_exceptions_match_the_real_cpu) @test(sake-wasm::differential float::an_exact_tiny_store_is_refused_only_while_underflow_is_unmasked)
    #[must_use]
    pub(crate) const fn storing(self, denormal: bool, control: u16) -> Exceptions {
        let raised = self.without_denormal();
        if denormal && control & Exceptions::UNDERFLOW.0 == 0 { raised.with(Exceptions::UNDERFLOW) } else { raised }
    }

    /// 両方の例外。
    ///
    /// # 契約
    /// - 後: `self` と `other` のどちらかにある例外の全て @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    pub const fn with(self, other: Exceptions) -> Exceptions {
        Exceptions(self.0 | other.0)
    }

    /// `other` の例外を全て含むか。
    ///
    /// # 契約
    /// - 後: `other` の例外が全て `self` にあるとき `true` @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    pub const fn contains(self, other: Exceptions) -> bool {
        self.0 & other.0 == other.0
    }
}

/// 丸める精度 (制御語の PC)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precision {
    /// 24 ビット (PC = 0)。
    Single,
    /// 53 ビット (PC = 2)。
    Double,
    /// 64 ビット (PC = 3)。
    Extended,
}

impl Precision {
    /// 制御語の PC (ビット 8・9) から。予約の値 1 は、実機と同じく 64 ビットとして扱う
    /// (checks/x86-oracle が確かめる)。
    ///
    /// # 契約
    /// - 後: 制御語のビット 8・9 が 0 なら単精度、2 なら倍精度、3 と予約の 1 なら拡張精度 @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    pub const fn from_control(control: u16) -> Precision {
        match (control >> 8) & 3 {
            0 => Precision::Single,
            2 => Precision::Double,
            _ => Precision::Extended,
        }
    }
}

/// 丸めの方向 (制御語の RC)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding {
    /// 最も近い値 (同じ近さなら偶数)。
    Nearest,
    /// 負の無限大の方向。
    Down,
    /// 正の無限大の方向。
    Up,
    /// 0 の方向。
    Zero,
}

impl Rounding {
    /// 制御語の RC (ビット 10・11) から。
    ///
    /// # 契約
    /// - 後: 制御語のビット 10・11 が 0 なら最も近い値、1 なら負の方向、2 なら正の方向、3 なら 0 の方向 @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    pub const fn from_control(control: u16) -> Rounding {
        match (control >> 10) & 3 {
            0 => Rounding::Nearest,
            1 => Rounding::Down,
            2 => Rounding::Up,
            _ => Rounding::Zero,
        }
    }

    /// 符号 `negative` の値を、0 から遠ざかる方向へ丸めるか (方向つきの丸め)。
    pub(crate) const fn away(self, negative: bool) -> bool {
        match self {
            Rounding::Down => negative,
            Rounding::Up => !negative,
            Rounding::Nearest | Rounding::Zero => false,
        }
    }
}

/// FIST・FISTP が書く符号つき整数の幅。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Integer {
    /// 16 ビット (m16int)。
    I16,
    /// 32 ビット (m32int)。
    I32,
    /// 64 ビット (m64int)。
    I64,
}

impl Integer {
    /// (整数の不定値 = 最小の値、絶対値の上限 = 最小の値の絶対値)。
    pub(super) const fn range(self) -> (i64, u64) {
        match self {
            Integer::I16 => (-0x8000, 0x8000),
            Integer::I32 => (-0x8000_0000, 0x8000_0000),
            Integer::I64 => (i64::MIN, 1 << 63),
        }
    }
}
