//! 資源と DIB の中の little endian の数の読み取り。

#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent};

/// `bytes` の `at` からの little endian の 16 ビット (外なら 0)。
///
/// # 契約
/// - 後: `at` からの 2 バイトが全て中にあればその値、他は 0 @test(words_read_little_endian_and_zero_outside)
///
/// 篩型で絞らない: 切れ端と位置はどの値でも
#[must_use]
pub fn word(bytes: &[u8], at: usize) -> u16 {
    bytes.get(at..at.saturating_add(2)).and_then(|pair| pair.try_into().ok()).map(u16::from_le_bytes).absent(Absent::PastEnd, 0)
}

/// `bytes` の `at` からの little endian の 32 ビット (外なら 0)。
///
/// # 契約
/// - 後: `at` からの 4 バイトが全て中にあればその値、他は 0 @test(words_read_little_endian_and_zero_outside)
///
/// 篩型で絞らない: 切れ端と位置はどの値でも
#[must_use]
pub fn dword(bytes: &[u8], at: usize) -> u32 {
    bytes.get(at..at.saturating_add(4)).and_then(|quad| quad.try_into().ok()).map(u32::from_le_bytes).absent(Absent::PastEnd, 0)
}
