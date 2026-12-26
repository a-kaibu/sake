//! 言語の名前の部分の数え方 (NLS の名前の決まり)。
//!
//! Windows 実機 (guest/dwfall.golden) に一致する規則。

/// ASCII の英字を小文字にする。
///
/// # 契約
/// - 後: A から Z は a から z、他はそのまま @kani(dwrite_locale_units) @test(the_part_counts_every_unit)
///
/// 篩型で絞らない: 単位はどの値でも
#[must_use]
pub const fn lower(unit: u16) -> u16 {
    match unit {
        0x41..=0x5A => unit.wrapping_add(0x20),
        _ => unit,
    }
}

/// 区切りの間の一つの部分の数え方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Part {
    /// 英字の数。
    pub letters: usize,
    /// 数字の数。
    pub digits: usize,
    /// 他の単位を含むか。
    pub other: bool,
}

impl Part {
    /// 単位を一つ数える。
    ///
    /// # 契約
    /// - 後: 英字か数字を一つ増やすか、他の単位を含む印を立てた数え方 @kani(dwrite_locale_units) @test(the_part_counts_every_unit)
    ///
    /// 篩型で絞らない: 単位はどの値でも
    #[must_use]
    pub const fn with(self, unit: u16) -> Part {
        match lower(unit) {
            0x61..=0x7A => Part { letters: self.letters.saturating_add(1), ..self },
            0x30..=0x39 => Part { digits: self.digits.saturating_add(1), ..self },
            _ => Part { other: true, ..self },
        }
    }

    /// 英字だけの `count` 文字か。
    ///
    /// # 契約
    /// - 後: 英字が `count` で、他に何も無ければ真 @kani(dwrite_locale_units) @test(the_part_counts_every_unit)
    ///
    /// 篩型で絞らない: 数はどの値でも (比べるだけ)
    #[must_use]
    pub const fn only_letters(self, count: usize) -> bool {
        self.letters == count && self.digits == 0 && !self.other
    }

    /// 英字か数字の 1 から 8 文字か。
    ///
    /// # 契約
    /// - 後: 英字と数字が合わせて 1 から 8 で、他の単位が無ければ真 @kani(dwrite_locale_units) @test(the_part_counts_every_unit)
    #[must_use]
    pub const fn plain(self) -> bool {
        let count = self.letters.saturating_add(self.digits);
        !self.other && count >= 1 && count <= 8
    }

    /// 国の部分 (英字 2 文字か数字 3 文字) か。
    ///
    /// # 契約
    /// - 後: 英字だけの 2 文字か、数字だけの 3 文字なら真 @kani(dwrite_locale_units) @test(the_part_counts_every_unit)
    #[must_use]
    pub const fn region(self) -> bool {
        self.only_letters(2) || (self.digits == 3 && self.letters == 0 && !self.other)
    }
}

#[cfg(test)]
mod tests;
