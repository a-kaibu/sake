//! 文字列の単位と文字。

use sake_num::{Absent, OrAbsent as _};

/// UTF-16 の並び `units` の初めの文字と、その単位の数。
///
/// # 契約
/// - 拒む: 並びが空なら `None`
/// - 後: 対になった代用対なら合わせた文字と 2、他は単位そのものと 1 @kani(dwrite_fallback_characters) @test(sake::guests dwfall::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位はどの並びでも (場合を分けるだけ)
pub fn character(units: &[u16]) -> Option<(u32, usize)> {
    let (high, rest) = units.split_first()?;
    let (high, low) = (u32::from(*high), rest.first().copied().map(u32::from).absent(Absent::Empty, 0));
    if high & 0xFC00 == 0xD800 && low & 0xFC00 == 0xDC00 {
        Some(((((high & 0x3FF) << 10) | (low & 0x3FF)).wrapping_add(0x1_0000), 2))
    } else {
        Some((high, 1))
    }
}

/// 異体字の選択か。
///
/// # 契約
/// - 後: 異体字の選択なら真 @kani(dwrite_typeset_characters) @test(sake::guests dwlines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字はどの値でも (比べるだけ)
#[must_use]
pub const fn is_selector(point: u32) -> bool {
    matches!(point, 0xFE00..=0xFE0F | 0xE_0100..=0xE_01EF)
}

/// 文字の並びのうち持っている窓の位置。位置は単位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reach {
    /// 並びの長さ。
    pub length: usize,
    /// 窓の初めの位置。
    pub from: usize,
    /// 読む位置。
    pub at: usize,
}

impl Reach {
    /// 読む位置から並びの終わりまでの単位の数と、`window` の持っている残り。終わりなら `None`。
    ///
    /// # 契約
    /// - 拒む: 読む位置が並びの終わりより後ろなら `None`
    /// - 後: 残りは読む位置からの窓の中身。窓の前か後ろなら空 @test(the_reach_holds_the_rest_of_the_window)
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲を確かめる)
    #[must_use]
    pub fn held(self, window: &[u16]) -> Option<(usize, &[u16])> {
        let left = self.length.checked_sub(self.at).filter(|left| *left != 0)?;
        let held = self.at.checked_sub(self.from).and_then(|skip| window.get(skip..)).absent_default(Absent::PastEnd);
        Some((left, held))
    }
}

/// 尋ねた範囲の初めの位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Origin(pub u32);

impl Origin {
    /// 範囲の `by` 番目の単位の位置 (32 ビットで回る)。
    #[must_use]
    pub const fn at(self, by: u32) -> u32 {
        self.0.wrapping_add(by)
    }
}

#[cfg(test)]
mod tests;

