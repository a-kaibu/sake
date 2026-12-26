//! ファイルの位置の移動と、64 ビットの値の上下の半分。

use sake_num::Clamped;

/// 64 ビットの値の半分ずつ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Halves {
    /// 下の 32 ビット。
    pub low: u32,
    /// 上の 32 ビット。
    pub high: u32,
}

/// 32 ビットの二つの半分を 64 ビットにする。
///
/// # 契約
/// - 後: `high` を上の 32 ビット、`low` を下の 32 ビットにした値
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[must_use]
pub fn join(Halves { low, high }: Halves) -> u64 {
    u64::from(high) << 32 | u64::from(low)
}

/// 64 ビットを下と上の 32 ビットに分ける。
///
/// # 契約
/// - 後: 下と上の 32 ビット。`join(split(v)) == v`
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[must_use]
pub fn split(value: u64) -> (u32, u32) {
    let low = u32::clamped(value & 0xFFFF_FFFF);
    let high = u32::clamped(value >> 32);
    (low, high)
}

/// 位置 `origin` から `distance` 動いた位置。
///
/// # 契約
/// - 拒む: 0 より前か、符号つきの 64 ビットに収まらない位置なら `None` @kani(seek_moves_within_signed_positions)
/// - 後: `origin` に `distance` を足した位置 @kani(seek_moves_within_signed_positions)
///
/// 篩型で絞らない: 収まりは符号つきと符号なしの混ざった和の性質で、Kani で 64 ビットの全域を確かめる
#[must_use]
pub const fn moved(origin: u64, distance: i64) -> Option<u64> {
    match origin.checked_add_signed(distance) {
        Some(position) if position.cast_signed() >= 0 => Some(position),
        Some(_) | None => None,
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
