//! どの ANSI コードページでも同じに読める文字列。

/// ASCII だけの UTF-16 の文字列の、どの ANSI コードページでも同じバイト。
///
/// # 契約
/// - 拒む: ASCII でない単位があれば `None`
/// - 後: 単位ごとの 1 バイト @test(ascii_text_is_one_byte_a_unit)
#[must_use]
pub fn ascii(units: &[u16]) -> Option<Vec<u8>> {
    units.iter().map(|unit| u8::try_from(*unit).ok().filter(u8::is_ascii)).collect()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        /// ASCII の文字列は 1 単位が 1 バイトで、他の文字のある文字列は無い。
        #[test]
        fn ascii_text_is_one_byte_a_unit(units in prop::collection::vec(prop_oneof![9 => 0u16..0x80, 1 => any::<u16>()], 0..12)) {
            let expected = units.iter().all(|unit| *unit < 0x80);
            let bytes = ascii(&units);
            prop_assert_eq!(bytes.is_some(), expected);
            if let Some(bytes) = bytes {
                prop_assert_eq!(bytes.into_iter().map(u16::from).collect::<Vec<_>>(), units);
            }
        }
    }
}
