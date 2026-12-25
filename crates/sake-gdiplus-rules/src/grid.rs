//! 描く先の位置と画素の境。

#[cfg(kani)]
mod proofs;

use sake_raster::division::ceil_div;
use sake_vector::real::Real;

/// 画素の中の位置の細かさ (16)。
pub const FINE: Real = Real::from_bits(0x4180_0000);

/// 位置 `at` から始まる塗りの、始めの画素。終わりの位置なら、塗らない始めの画素。
///
/// # 契約
/// - 後: 1/16 画素の一番近い位置 (同じ近さなら上) へ直してから、画素の境へ切り上げた数。直した位置が 32 ビットに入らないか NaN なら、-2^31 から切り上げる @test(sake::guests gdipgfx::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[must_use]
pub fn first_pixel(at: Real) -> i32 {
    raised((at * FINE).to_int().cast_signed())
}

/// 1/16 画素の位置 `at` を画素の境へ切り上げる。
///
/// # 契約
/// - 後: `at` 以上の最小の 16 の倍数を 16 で割った数 @kani(gdiplus_pixel_edges)
///
/// 篩型で絞らない: 位置はどの値でも
fn raised(at: i32) -> i32 {
    ceil_div(at, 16)
}
