//! 命令のオペランドの見方: 符号・端数・静かな NaN・番地の揃い。

/// 整数を符号つきと見るか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sign {
    /// 符号つき。
    Signed,
    /// 符号なし。
    Unsigned,
}

impl Sign {
    /// 命令の、符号なしを表す欄 (arm64 の U) の読み方。
    ///
    /// # 契約
    /// - 後: 立っていれば符号なし @test(an_unsigned_bit_names_the_sign)
    #[must_use]
    pub const fn from_unsigned_bit(set: bool) -> Self {
        if set { Self::Unsigned } else { Self::Signed }
    }

    /// 逆の見方。
    ///
    /// # 契約
    /// - 後: 符号つきなら符号なし、符号なしなら符号つき @test(an_unsigned_bit_names_the_sign)
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Signed => Self::Unsigned,
            Self::Unsigned => Self::Signed,
        }
    }

    /// 符号つきか。
    ///
    /// # 契約
    /// - 後: [`Sign::Signed`] だけが `true` @test(an_unsigned_bit_names_the_sign)
    #[must_use]
    pub const fn is_signed(self) -> bool {
        matches!(self, Self::Signed)
    }
}

/// 整数に収まらない下の部分 (小数部や、右へずらして出るビット) の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fraction {
    /// 捨てる。
    Cut,
    /// 命令か制御レジスタの決めた向きに丸める。
    Rounded,
}

impl Fraction {
    /// 命令の、丸めるかを表す欄の読み方。
    ///
    /// # 契約
    /// - 後: 立っていれば丸める @test(a_rounding_bit_names_the_fraction)
    #[must_use]
    pub const fn rounded_if(set: bool) -> Self {
        if set { Self::Rounded } else { Self::Cut }
    }
}

/// 大小を比べる命令の、静かな NaN の扱い。信号を出す NaN はどちらでも無効な演算になる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QuietNan {
    /// 例外を起こさず、順序が無いとだけ答える。
    Passes,
    /// 無効な演算にする。
    Raises,
}

impl QuietNan {
    /// 命令の、静かな NaN でも例外を起こすかを表す欄の読み方。
    ///
    /// # 契約
    /// - 後: 立っていれば無効な演算にする @test(a_signaling_bit_names_the_quiet_nan)
    #[must_use]
    pub const fn raises_if(set: bool) -> Self {
        if set { Self::Raises } else { Self::Passes }
    }

    /// 無効な演算にするか。
    ///
    /// # 契約
    /// - 後: [`QuietNan::Raises`] だけが `true` @test(a_signaling_bit_names_the_quiet_nan)
    #[must_use]
    pub const fn raises(self) -> bool {
        matches!(self, Self::Raises)
    }
}

/// 16 バイトのメモリの番地に求める揃い。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Alignment {
    /// 16 の倍数。違えば例外。
    Sixteen,
    /// どの番地でもよい。
    Any,
}

impl Alignment {
    /// 二項演算のメモリの元に求める揃い。読む大きさが 16 バイトのときだけ揃いが要る。
    ///
    /// # 契約
    /// - 後: 16 バイトは 16 の倍数、他はどの番地でもよい @test(only_whole_operands_need_alignment)
    #[must_use]
    pub const fn of_operand(bytes: u8) -> Self {
        if bytes == 16 { Self::Sixteen } else { Self::Any }
    }
}
