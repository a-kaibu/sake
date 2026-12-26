//! パスの名前の単位の分け方。

/// 区切りの `\`。
pub const BACKSLASH: u16 = 0x5C;
/// 区切りの `/`。
pub const SLASH: u16 = 0x2F;

/// パスの区切りの単位か。
///
/// # 契約
/// - 後: 0x5C か 0x2F なら真 @test(a_separator_is_one_of_two_units)
///
/// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
#[must_use]
pub const fn separator(unit: u16) -> bool {
    unit == BACKSLASH || unit == SLASH
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::separator;

    proptest! {
        /// 区切りで分けた名前をつなぎ直せば、`/` を `\` にした元のパスになる。
        #[test]
        fn a_separator_is_one_of_two_units(units in prop::collection::vec(prop_oneof![Just(0x2Fu16), Just(0x5C), 0x20u16..0x80, any::<u16>()], 0..20)) {
            let names: Vec<&[u16]> = units.split(|unit| separator(*unit)).collect();
            prop_assert!(names.iter().all(|name| !name.contains(&0x2F) && !name.contains(&0x5C)));
            let wanted: Vec<u16> = units.iter().map(|unit| if *unit == 0x2F { 0x5C } else { *unit }).collect();
            prop_assert_eq!(names.join(&0x5C), wanted);
        }
    }
}
