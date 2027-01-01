//! TABBEDTEXTOUT のタブの位置の並び (16 ビットの符号つきの整数) を 32 ビットに広げる計算。

#[cfg(test)]
mod tests;

/// `number` 個のタブの位置のバイト数。負の数と 0 は `None`。
///
/// # 契約
/// - 後: 正の `number` の 2 倍 @test(a_position_takes_two_bytes)
#[must_use]
pub fn length(number: u32) -> Option<usize> {
    usize::try_from(number.cast_signed()).ok().filter(|number| *number != 0).map(|number| number.saturating_mul(2))
}

/// 16 ビットの整数の並び `narrow` を、32 ビットの整数の並びのバイトにする。
///
/// # 契約
/// - 後: 一つずつ符号を保って広げる (余った一バイトは捨てる) @test(the_positions_keep_their_signs)
#[must_use]
pub fn widened(narrow: &[u8]) -> Vec<u8> {
    narrow.as_chunks::<2>().0.iter().flat_map(|word| i32::from(i16::from_le_bytes(*word)).to_le_bytes()).collect()
}
