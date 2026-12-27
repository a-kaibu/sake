//! 値の形式 (半精度・単精度・倍精度) と、そのビットの区切り。

/// 値の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precision {
    /// 半精度 (16 ビット)。
    Half,
    /// 単精度 (32 ビット)。
    Single,
    /// 倍精度 (64 ビット)。
    Double,
}

impl Precision {
    /// 仮数の欄のビット数。
    ///
    /// # 契約
    /// - 後: 10・23・52 のどれか @flux @test(the_formats_match_the_host)
    #[flux_rs::spec(fn(Self) -> u32{v: 10 <= v && v <= 52})]
    #[must_use]
    pub const fn fraction(self) -> u32 {
        match self {
            Precision::Half => 10,
            Precision::Single => 23,
            Precision::Double => 52,
        }
    }

    /// 全体のビット数。
    ///
    /// # 契約
    /// - 後: 16・32・64 のどれか @flux @test(the_formats_match_the_host)
    #[flux_rs::spec(fn(Self) -> u32{v: 16 <= v && v <= 64})]
    #[must_use]
    pub const fn bits(self) -> u32 {
        match self {
            Precision::Half => 16,
            Precision::Single => 32,
            Precision::Double => 64,
        }
    }

    /// 指数の欄の偏り。
    ///
    /// # 契約
    /// - 後: 15・127・1023 のどれか @flux @test(the_formats_match_the_host)
    #[flux_rs::spec(fn(Self) -> i32{v: 15 <= v && v <= 1023})]
    pub(super) const fn bias(self) -> i32 {
        match self {
            Precision::Half => 15,
            Precision::Single => 127,
            Precision::Double => 1023,
        }
    }

    /// 指数の欄の最大 (全て 1)。
    ///
    /// # 契約
    /// - 後: 31・255・2047 のどれか @test(the_formats_match_the_host)
    pub(super) const fn top(self) -> u64 {
        match self {
            Precision::Half => 0x1F,
            Precision::Single => 0xFF,
            Precision::Double => 0x7FF,
        }
    }

    /// 符号のビット。
    ///
    /// # 契約
    /// - 後: 最上位のビットだけが 1 の値 @test(the_formats_match_the_host)
    #[must_use]
    pub const fn sign(self) -> u64 {
        1u64.wrapping_shl(self.bits().wrapping_sub(1))
    }

    /// 静かな NaN の印 (仮数の欄の最上位のビット)。
    ///
    /// # 契約
    /// - 後: 仮数の欄の最上位のビットだけが 1 の値 @test(the_formats_match_the_host)
    pub(super) const fn quiet(self) -> u64 {
        1u64.wrapping_shl(self.fraction().wrapping_sub(1))
    }

    /// 0。
    ///
    /// # 契約
    /// - 後: 符号 `negative` の 0 のビット @test(special_values_follow_the_rules_of_arm)
    pub(super) const fn zero(self, negative: bool) -> u64 {
        if negative { self.sign() } else { 0 }
    }

    /// 無限大。
    ///
    /// # 契約
    /// - 後: 符号 `negative` の無限大のビット @test(special_values_follow_the_rules_of_arm)
    pub(super) const fn infinity(self, negative: bool) -> u64 {
        self.zero(negative) | self.top().wrapping_shl(self.fraction())
    }

    /// 既定の NaN (符号は正で、静かな NaN の印だけが立つ)。
    ///
    /// # 契約
    /// - 後: 既定の NaN のビット @test(special_values_follow_the_rules_of_arm)
    pub(super) const fn default_nan(self) -> u64 {
        self.infinity(false) | self.quiet()
    }
}
