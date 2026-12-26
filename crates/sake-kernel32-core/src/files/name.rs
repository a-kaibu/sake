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
pub(super) const fn separator(unit: u16) -> bool {
    unit == BACKSLASH || unit == SLASH
}

#[cfg(test)]
mod tests {
    use super::separator;

    #[test]
    fn a_separator_is_one_of_two_units() {
        let found: Vec<u16> = (0..=u16::MAX).filter(|unit| separator(*unit)).collect();
        assert_eq!(found, [0x2F, 0x5C]);
    }
}
