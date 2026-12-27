//! `rand` の数の列 (Park と Miller の最小標準の生成器)。

/// 法 (2^31 - 1、素数)。
const MODULUS: u64 = 0x7FFF_FFFF;
/// 掛ける数。
const MULTIPLIER: u64 = 16807;

/// `state` の次の数。これが次の状態で、`rand` の戻り値。`srand` をしていない状態は 1。
///
/// # 契約
/// - 後: 1 以上 2^31 - 1 未満の数からは、同じ範囲の数 @test(the_sequence_stays_in_range)
#[must_use]
pub fn next(state: u32) -> u32 {
    let next = u64::from(state).saturating_mul(MULTIPLIER) % MODULUS;
    let [a, b, c, d, ..] = next.to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
}

#[cfg(test)]
mod tests;
