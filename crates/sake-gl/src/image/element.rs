//! 画像の要素の型と、数への直し方。

use super::*;

gl_enum! {
    /// 要素の型の語。
    TypeName {
        /// 符号の付いた 8 ビット。
        Byte = 0x1400,
        /// 符号の無い 8 ビット。
        UnsignedByte = 0x1401,
        /// 符号の付いた 16 ビット。
        Short = 0x1402,
        /// 符号の無い 16 ビット。
        UnsignedShort = 0x1403,
        /// 符号の付いた 32 ビット。
        Int = 0x1404,
        /// 符号の無い 32 ビット。
        UnsignedInt = 0x1405,
        /// 単精度。
        Float = 0x1406,
        /// 一画素が一ビット。
        Bitmap = 0x1a00,
    }
}

/// 一つの要素の型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Element {
    /// 符号の付いた 8 ビット。
    Byte,
    /// 符号の無い 8 ビット。
    UnsignedByte,
    /// 符号の付いた 16 ビット。
    Short,
    /// 符号の無い 16 ビット。
    UnsignedShort,
    /// 符号の付いた 32 ビット。
    Int,
    /// 符号の無い 32 ビット。
    UnsignedInt,
    /// 単精度。
    Float,
}

/// 要素のメモリのバイト (小さい型は初めの方だけ)。
pub(super) type Word = [u8; 4];

impl Element {
    /// バイト数。
    ///
    /// # 契約
    /// - 後: 1・2・4 @test(elements_come_back_as_measured)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> usize{bytes: 1 <= bytes && bytes <= 4})]
    pub const fn bytes(self) -> usize {
        match self {
            Element::Byte | Element::UnsignedByte => 1,
            Element::Short | Element::UnsignedShort => 2,
            Element::Int | Element::UnsignedInt | Element::Float => 4,
        }
    }

    /// 0 から 1 の成分 `value` の要素。
    ///
    /// # 契約
    /// - 後: 符号の無い 8 ビットだけは四捨五入、他は単精度で倍率を掛けて切り捨てる。単精度はそのまま @test(elements_come_back_as_measured)
    #[must_use]
    pub fn from_component(self, value: f32) -> Word {
        let small = |value: f32| truncated(value.floor()).to_le_bytes();
        match self {
            Element::Byte => small(value * 127.5),
            Element::UnsignedByte => small(value * 255.0 + 0.5),
            Element::Short => small(value * 32767.5),
            Element::UnsignedShort => small(value * 65535.0),
            Element::Int => truncated(value * 2_147_482_496.0).to_le_bytes(),
            Element::UnsignedInt => unsigned(value * 4_294_964_992.0).to_le_bytes(),
            Element::Float => value.to_le_bytes(),
        }
    }

    /// テクスチャの、0 から 1 の成分 `value` の要素。
    ///
    /// # 契約
    /// - 後: 符号の無い 16 ビットは四捨五入、他は [`Element::from_component`] と同じ @test(elements_come_back_as_measured) @test(sake::guests gltexel::the_default_host_matches_windows)
    #[must_use]
    pub fn from_texel(self, value: f32) -> Word {
        if self == Element::UnsignedShort { truncated((value * 65535.0 + 0.5).floor()).to_le_bytes() } else { self.from_component(value) }
    }

    /// 番号 `word` の要素。
    ///
    /// # 契約
    /// - 後: 符号の付いた型は番号の下の 7・15・31 ビット、他は下から入るだけ。単精度は最も近い値 @test(elements_come_back_as_measured)
    #[must_use]
    pub fn from_index(self, word: u32) -> Word {
        match self {
            Element::Byte => (word & 0x7f).to_le_bytes(),
            Element::Short => (word & 0x7fff).to_le_bytes(),
            Element::Int => (word & 0x7fff_ffff).to_le_bytes(),
            Element::UnsignedByte | Element::UnsignedShort | Element::UnsignedInt => word.to_le_bytes(),
            Element::Float => narrow(f64::from(word)).to_le_bytes(),
        }
    }

    /// 要素 `word` の数。
    ///
    /// # 契約
    /// - 後: 型の通りに読んだ整数か単精度の値 @test(elements_become_the_measured_values)
    #[must_use]
    pub fn number(self, word: Word) -> f64 {
        let [low, high, ..] = word;
        match self {
            Element::Byte => f64::from(low.cast_signed()),
            Element::UnsignedByte => f64::from(low),
            Element::Short => f64::from(i16::from_le_bytes([low, high])),
            Element::UnsignedShort => f64::from(u16::from_le_bytes([low, high])),
            Element::Int => f64::from(i32::from_le_bytes(word)),
            Element::UnsignedInt => f64::from(u32::from_le_bytes(word)),
            Element::Float => f64::from(f32::from_le_bytes(word)),
        }
    }

    /// 要素 `word` の、色の成分としての値。
    ///
    /// # 契約
    /// - 後: 符号の無い整数は最も大きい値で割り、符号の付いた整数は 2 倍に 1 を足して割る。32 ビットの整数は単精度にして、割る代わりに [`INT_SCALE`] を掛ける。単精度は NaN なら 0、無限大なら ±1、他はそのまま @test(elements_become_the_measured_values)
    #[must_use]
    pub fn component(self, word: Word) -> f64 {
        let number = self.number(word);
        match self {
            Element::UnsignedByte => number / 255.0,
            Element::Byte => (2.0 * number + 1.0) / 255.0,
            Element::UnsignedShort => number / 65535.0,
            Element::Short => (2.0 * number + 1.0) / 65535.0,
            Element::UnsignedInt => f64::from(narrow(number) * INT_SCALE),
            Element::Int => f64::from(narrow(2.0 * number + 1.0) * INT_SCALE),
            Element::Float if number.is_nan() => 0.0,
            Element::Float if number.is_infinite() => number.signum(),
            Element::Float => number,
        }
    }

    /// 奥行きの画像の要素 `word` を `change` で変えた、窓の奥行きの固定小数点 (2 の 32 乗が 1)。
    ///
    /// # 契約
    /// - 後: 変えない符号の無い 32 ビットは一番下のビットだけを落とした語、他は 0 から 1 にした単精度の値の 2^31 倍を切り捨てて 2 倍した語 @test(depth_elements_become_fixed_points)
    #[must_use]
    pub fn depth(self, word: Word, change: ScaleBias) -> u64 {
        let number = self.number(word);
        let single = narrow(number);
        let value = match self {
            Element::Byte => (2.0 * single + 1.0) / 255.0,
            Element::UnsignedByte => single / 255.0,
            Element::Short => (2.0 * single + 1.0) * (1.0 / 65535.0),
            Element::UnsignedShort => single / 65535.0,
            Element::Int => single * (1.0 / 2_147_482_624.0),
            Element::UnsignedInt if change == ScaleBias::NONE => return u64::from(u32::from_le_bytes(word) & !1),
            Element::UnsignedInt => narrow(number / 4_294_967_295.0),
            Element::Float => single,
        };
        let value = value * change.scale + change.bias;
        wide(f64::from(value.clamp(0.0, 1.0) * 2_147_483_648.0)) << 1
    }
}

/// 要素 `element` のバイト数。
///
/// # 契約
/// - 後: [`Element::bytes`] と同じ数 @test(rows_follow_the_store)
pub(super) const fn width(element: Element) -> u64 {
    match element.bytes() {
        1 => 1,
        2 => 2,
        _ => 4,
    }
}

/// 一行の要素のバイト `bytes` から、要素を順に取り出す。
///
/// # 契約
/// - 後: 要素ごとの、下のバイトから並べた語。`swap` ならバイトの順を逆に読む @test(words_are_swapped)
#[must_use]
pub fn words(bytes: &[u8], element: Element, swap: bool) -> Vec<Word> {
    let ordered = bytes.chunks_exact(element.bytes()).map(|chunk| {
        let mut word = [0; 4];
        if swap {
            word.iter_mut().zip(chunk.iter().rev()).for_each(|(to, from)| *to = *from);
        } else {
            word.iter_mut().zip(chunk).for_each(|(to, from)| *to = *from);
        }
        word
    });
    ordered.collect()
}

/// 要素 `word` を `to` へ書く。
///
/// # 契約
/// - 後: 下のバイトから `to` の長さだけ。`swap` ならバイトの順を逆に書く @test(words_are_swapped)
#[flux_rs::spec(fn(&mut [u8], [u8; 4], bool))]
pub fn put_word(to: &mut [u8], word: Word, swap: bool) {
    if swap {
        to.iter_mut().rev().zip(word).for_each(|(to, from)| *to = from);
    } else {
        to.iter_mut().zip(word).for_each(|(to, from)| *to = from);
    }
}
