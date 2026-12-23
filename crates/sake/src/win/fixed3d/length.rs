//! 向きの長さ。
//!
//! 節: D3D8.VERTEX.UNIT (長さの逆数は、1 から 2 と 2 から 4 をそれぞれ 256 に分けた区切りの間の直線で求める)。
use crate::win::single::narrow;

/// 仮数の、区切りの中の所を表すビット。
const WITHIN: u32 = 0x7FFF;
/// 仮数。
const FRACTION: u32 = 0x7F_FFFF;

/// 二つの向きの内積。
///
/// # 契約
/// - 後: 初めの成分から順に足した単精度の和 @test(sake::guests d3d8light::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn([f32; _], [f32; _]) -> f32)]
pub(super) fn dot([ax, ay, az]: [f32; 3], [bx, by, bz]: [f32; 3]) -> f32 {
    ax * bx + ay * by + az * bz
}

/// 平方根の逆数。
///
/// # 契約
/// - 後: 値を 4 の累乗で割って 1 以上 4 未満にし、区切りの両端の正しい値を通る直線 (傾きと切片を単精度へ丸める) で求めて、戻した値 @test(sake::guests d3d8process::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (ビットのまま読む)
#[flux_rs::spec(fn(f32) -> f32)]
fn rooted(square: f32) -> f32 {
    let bits = square.to_bits();
    let power = bits >> 23 & 0xFF;
    let is_even = power & 1 == 0;
    let near = f32::from_bits(bits & FRACTION | if is_even { 0x4000_0000 } else { 0x3F80_0000 });
    let left = near.to_bits() & !WITHIN;
    let [left, right] = [left, left.wrapping_add(WITHIN + 1)].map(|bits| f64::from(f32::from_bits(bits)));
    let [high, low] = [left, right].map(|edge| f64::from(narrow(1.0 / edge.sqrt())));
    let slope = narrow((low - high) / (right - left));
    let base = narrow(high - f64::from(slope) * left);
    (slope * near + base) * f32::from_bits((381u32.wrapping_add(u32::from(is_even)).wrapping_sub(power) / 2) << 23)
}

/// 長さを 1 にした向きと、元の長さ。
///
/// # 契約
/// - 後: 成分ごとに長さの逆数を掛けた向きと、長さの二乗に逆数を掛けた長さ @test(sake::guests d3d8process::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn([f32; _]) -> ([f32; _], f32))]
pub(super) fn unit(way: [f32; 3]) -> ([f32; 3], f32) {
    let square = dot(way, way);
    let share = rooted(square);
    (way.map(|value| value * share), square * share)
}
