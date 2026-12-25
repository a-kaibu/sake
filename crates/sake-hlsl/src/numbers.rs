//! 数え上げた長さと番号を、シェーダーの語と成分の幅に直す。

use sake_num::host_len;
use sake_raster::single::{floor_i32, floor_i64};

#[cfg(kani)]
mod proofs;

/// 長さか番号 `at` を 32 ビットにする。32 ビットに収まらない長さの容器は作れない ([`sake_shader::dxbc::assemble`] が
/// 拒む) ので、端で止めた値が答えに出ることは無い。
///
/// # 契約
/// - 後: 同じ値。32 ビットに収まらなければ一番大きい値 @kani(narrow_numbers)
///
/// 篩型で絞らない: 長さはどの値でも (端で止まる)
#[flux_rs::spec(fn(usize) -> u32)]
pub(super) fn short(at: usize) -> u32 {
    let [first, second, third, fourth, ..] = at.min(host_len(u32::MAX)).to_le_bytes();
    u32::from_le_bytes([first, second, third, fourth])
}

/// 成分の番号 `at` を 8 ビットにする。
///
/// # 契約
/// - 後: 同じ値。8 ビットに収まらなければ一番大きい値 @kani(narrow_numbers)
///
/// 篩型で絞らない: 番号はどの値でも (端で止まる)
#[flux_rs::spec(fn(usize) -> u8)]
pub(super) fn small(at: usize) -> u8 {
    let [low, ..] = at.min(usize::from(u8::MAX)).to_le_bytes();
    low
}

/// 倍精度の小数部を除いた、符号の付く 32 ビットの整数。
///
/// # 契約
/// - 後: 0 へ向かって切り捨てた整数。収まらなければ符号の側の端、NaN は 0 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (収まらなければ端で止まる)
#[flux_rs::spec(fn(f64) -> i32)]
pub(crate) fn truncate(value: f64) -> i32 {
    floor_i32(value.trunc())
}

/// 倍精度の小数部を除いた整数の、下の 32 ビット。
///
/// # 契約
/// - 後: 64 ビットの整数に切り捨てた値 (収まらなければ符号の側の端、NaN は 0) の下の 32 ビット @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (収まらなければ端で止まる)
#[flux_rs::spec(fn(f64) -> u32)]
pub(crate) fn truncate_unsigned(value: f64) -> u32 {
    let [a, b, c, d, ..] = floor_i64(value.trunc()).to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
}
