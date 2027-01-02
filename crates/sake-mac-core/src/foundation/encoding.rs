//! 文字列とバイトの間の変換 (`dataUsingEncoding:` と `initWithBytes:length:encoding:`)。

use super::string::{from_utf8, utf8};

/// 扱う文字の符号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    /// `NSASCIIStringEncoding`
    Ascii,
    /// `NSUTF8StringEncoding`
    Utf8,
    /// `NSISOLatin1StringEncoding`
    Latin1,
    /// `NSUnicodeStringEncoding` (印の付いた、この機械の並びの UTF-16)
    Utf16,
    /// `NSUTF16BigEndianStringEncoding`
    Utf16Big,
    /// `NSUTF16LittleEndianStringEncoding`
    Utf16Little,
}

impl Encoding {
    /// `NSStringEncoding` の値。
    ///
    /// # 契約
    /// - 拒む: ほかの値は `None`
    /// - 後: 値ごとの符号 @test(sake-mac-core foundation::encoding::tests::encodings_match_the_standard)
    #[must_use]
    pub const fn from_value(value: u64) -> Option<Self> {
        match value {
            1 => Some(Self::Ascii),
            4 => Some(Self::Utf8),
            5 => Some(Self::Latin1),
            10 => Some(Self::Utf16),
            0x9000_0100 => Some(Self::Utf16Big),
            0x9400_0100 => Some(Self::Utf16Little),
            _ => None,
        }
    }

    /// `units` をこの符号のバイトにする。表せない文字があれば `Ok(None)` (`nil`)。
    ///
    /// # 契約
    /// - 拒む: 実機の答えを測っていない形 (対にならないサロゲート、空の `NSUnicodeStringEncoding`) は `Err`
    /// - 後: 標準の符号と同じ並び @test(sake-mac-core foundation::encoding::tests::encodings_match_the_standard)
    pub fn encode(self, units: &[u16]) -> Result<Option<Vec<u8>>, Unmeasured> {
        let text = utf8(units).ok_or(Unmeasured)?;
        let narrow = |most: u16| units.iter().map(|&unit| u8::try_from(unit).ok().filter(|_| unit <= most)).collect::<Option<Vec<u8>>>();
        Ok(match self {
            Self::Ascii => narrow(0x7F),
            Self::Latin1 => narrow(0xFF),
            Self::Utf8 => Some(text),
            Self::Utf16 => {
                if units.is_empty() {
                    return Err(Unmeasured);
                }
                Some(core::iter::once(0xFEFF).chain(units.iter().copied()).flat_map(u16::to_le_bytes).collect())
            }
            Self::Utf16Big => Some(units.iter().copied().flat_map(u16::to_be_bytes).collect()),
            Self::Utf16Little => Some(units.iter().copied().flat_map(u16::to_le_bytes).collect()),
        })
    }

    /// `bytes` を読む。正しくない UTF-8 は `Ok(None)` (`nil`)。
    ///
    /// # 契約
    /// - 拒む: 測っていない形 (UTF-8 以外の符号、先頭の印) は `Err`
    /// - 後: 標準の UTF-8 の読み方 @test(sake-mac-core foundation::encoding::tests::encodings_match_the_standard)
    pub fn decode(self, bytes: &[u8]) -> Result<Option<Vec<u16>>, Unmeasured> {
        if self != Self::Utf8 || bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
            return Err(Unmeasured);
        }
        Ok(from_utf8(bytes))
    }
}

/// 実機の答えを測っていない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unmeasured;

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Encoding, Unmeasured};

    proptest! {
        #[test]
        fn encodings_match_the_standard(text in any::<String>()) {
            let units: Vec<u16> = text.encode_utf16().collect();
            prop_assert_eq!(Encoding::from_value(4), Some(Encoding::Utf8));
            prop_assert_eq!(Encoding::from_value(2), None);
            prop_assert_eq!(Encoding::Utf8.encode(&units), Ok(Some(text.clone().into_bytes())));
            let ascii = text.is_ascii().then(|| text.clone().into_bytes());
            prop_assert_eq!(Encoding::Ascii.encode(&units), Ok(ascii));
            let latin: Option<Vec<u8>> = text.chars().map(|c| u8::try_from(u32::from(c)).ok()).collect();
            prop_assert_eq!(Encoding::Latin1.encode(&units), Ok(latin));
            let big: Vec<u8> = units.iter().flat_map(|unit| unit.to_be_bytes()).collect();
            prop_assert_eq!(Encoding::Utf16Big.encode(&units), Ok(Some(big.clone())));
            let little: Vec<u8> = big.chunks(2).flat_map(|pair| pair.iter().rev().copied()).collect();
            prop_assert_eq!(Encoding::Utf16Little.encode(&units), Ok(Some(little.clone())));
            if !units.is_empty() {
                prop_assert_eq!(Encoding::Utf16.encode(&units), Ok(Some([vec![0xFF, 0xFE], little].concat())));
            }
            if !text.starts_with('\u{feff}') {
                prop_assert_eq!(Encoding::Utf8.decode(text.as_bytes()), Ok(Some(units)));
            }
            prop_assert_eq!(Encoding::Utf8.decode(&[0xFF]), Ok(None));
            prop_assert_eq!(Encoding::Ascii.decode(b"a"), Err(Unmeasured));
        }
    }
}
