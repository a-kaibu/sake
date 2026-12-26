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
