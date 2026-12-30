//! 整数の種類の、幅と範囲。

use super::*;

/// VARIANT の整数の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whole {
    /// VT_I1。
    Tiny,
    /// VT_UI1。
    Byte,
    /// VT_I2。
    Short,
    /// VT_UI2。
    Word,
    /// VT_I4。
    Long,
    /// VT_UI4。
    Dword,
    /// VT_I8。
    Huge,
    /// VT_UI8。
    Wide,
    /// VT_INT。
    Int,
    /// VT_UINT。
    Uint,
}

impl Whole {
    /// ビットの数。
    #[flux_rs::spec(fn(Self) -> u32{v: v == 8 || v == 16 || v == 32 || v == 64})]
    pub(super) const fn width(self) -> u32 {
        match self {
            Whole::Tiny | Whole::Byte => 8,
            Whole::Short | Whole::Word => 16,
            Whole::Long | Whole::Dword | Whole::Int | Whole::Uint => 32,
            Whole::Huge | Whole::Wide => 64,
        }
    }

    /// 符号つきか。
    pub(super) const fn signed(self) -> bool {
        matches!(self, Whole::Tiny | Whole::Short | Whole::Long | Whole::Huge | Whole::Int)
    }

    /// 下の幅のビット `bits` の値。
    ///
    /// # 契約
    /// - 後: 幅の外のビットは見ない @kani(oleaut_variant_number)
    #[must_use]
    pub fn value(self, bits: u64) -> i128 {
        let above = 64u32.saturating_sub(self.width());
        let top = bits << above;
        if self.signed() { i128::from(top.cast_signed() >> above) } else { i128::from(top >> above) }
    }

    /// 値 `value` を幅で切ったビット。
    ///
    /// # 契約
    /// - 後: 幅の中のビットだけで、[`Whole::value`] の逆 @kani(oleaut_variant_number)
    pub(super) fn cut(self, value: i128) -> u64 {
        let mask = u64::MAX >> 64u32.saturating_sub(self.width());
        let value = value.cast_unsigned();
        (u64::from(word(value, 32)) << 32 | u64::from(word(value, 0))) & mask
    }

    /// 範囲の中の値 `value` のビット。
    ///
    /// # 契約
    /// - 拒む: 種類の範囲の外なら DISP_E_OVERFLOW
    /// - 後: [`Whole::value`] で元の値に戻る @kani(oleaut_variant_number)
    pub(super) fn fit(self, value: i128) -> Result<u64, Refused> {
        let bits = self.cut(value);
        if self.value(bits) == value { Ok(bits) } else { Err(Refused::Overflow) }
    }

    /// 十進の文字列の、整数の部分の桁の数の最大。0 に大きな指数を付けた文字列だけが、値でなくこの数で断られる。
    ///
    /// # 契約
    /// - 後: 4 バイトの整数を通る種類は 10、VT_I8 は 19、他は 20 @test(sake::guests vardec::the_default_host_matches_windows)
    pub(super) const fn most(self) -> i32 {
        match self {
            Whole::Long | Whole::Word | Whole::Int => 10,
            Whole::Huge => 19,
            Whole::Tiny | Whole::Byte | Whole::Short | Whole::Dword | Whole::Uint | Whole::Wide => 20,
        }
    }

    /// 十六進と八進の文字列の、桁の数の最大。
    ///
    /// # 契約
    /// - 後: 2 バイトの整数を通る種類は 12、4 バイトを通る種類は 11、8 バイトは 21 @test(sake::guests vardec::the_default_host_matches_windows)
    const fn most_radix(self) -> usize {
        match self {
            Whole::Tiny | Whole::Byte | Whole::Short => 12,
            Whole::Word | Whole::Long | Whole::Dword | Whole::Int | Whole::Uint => 11,
            Whole::Huge | Whole::Wide => 21,
        }
    }

    /// 十六進か八進の数 `radix` のビット。
    ///
    /// # 契約
    /// - 拒む: 桁が多すぎれば DISP_E_TYPEMISMATCH、幅に入らなければ DISP_E_OVERFLOW
    /// - 後: 1・2 バイトの種類は、32 ビットを超える値なら下の 16 ビットだけを見る @test(sake::guests vardec::the_default_host_matches_windows)
    pub(super) fn radix(self, radix: Radix) -> Result<u64, Refused> {
        let bits = radix_bits(radix, self.most_radix())?;
        let half = u32::try_from(bits).ok();
        let long = || half.map(u32::cast_signed).map(i128::from).ok_or(Refused::Overflow);
        match self {
            Whole::Huge | Whole::Wide => Ok(bits),
            Whole::Long | Whole::Dword | Whole::Int | Whole::Uint => long().map(|value| self.cut(value)),
            Whole::Word => self.fit(long()?),
            Whole::Tiny | Whole::Byte | Whole::Short => {
                let short = if bits <= 0xFFFF || half.is_none() { Whole::Short.value(bits) } else { long()? };
                Whole::Short.fit(short)?;
                self.fit(short)
            }
        }
    }
}

/// 桁の数が `most` 以下の十六進か八進の数のビット。
///
/// # 契約
/// - 拒む: 桁が多ければ DISP_E_TYPEMISMATCH、64 ビットに入らなければ DISP_E_OVERFLOW
/// - 後: 値 @test(sake::guests vardec::the_default_host_matches_windows)
pub(super) fn radix_bits(radix: Radix, most: usize) -> Result<u64, Refused> {
    if radix.count > most { Err(Refused::Mismatch) } else { radix.bits.ok_or(Refused::Overflow) }
}

/// 桁の数が `most` 以下の十六進か八進の数の、符号つきの値。
///
/// # 契約
/// - 拒む: [`radix_bits`] の拒むもの
/// - 後: 32 ビットに入れば 32 ビットの、他は 64 ビットの符号つきの整数 @test(sake::guests vardec::the_default_host_matches_windows)
pub(super) fn radix_value(radix: Radix, most: usize) -> Result<i128, Refused> {
    let bits = radix_bits(radix, most)?;
    Ok(match u32::try_from(bits) {
        Ok(half) => i128::from(half.cast_signed()),
        Err(_) => i128::from(bits.cast_signed()),
    })
}
