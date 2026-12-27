//! 描く範囲と切り抜きの語の確かめ方。

use sake_raster::single::{nearest_f32, trunc_i32};

/// 測った位置と寸法の大きさの上限 (float の 32769)。
const FARTHEST: f32 = 32769.0;

/// 描く範囲 (左・上・幅・高さ・最小と最大の深さの float) を受けるか。
///
/// # 契約
/// - 拒む: 数でない語を除く、測っていない大きさの位置か寸法は `None`
/// - 後: 幅と高さが 0 以上で、深さが 0 から 1 の中の昇順なら真。数でない語は偽 @test(sake::guests d3d11swap::the_default_host_matches_windows) @kani(d3d11_viewports)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub fn viewport(words: [u32; 6]) -> Option<bool> {
    let [left, top, width, height, near, far] = words.map(f32::from_bits);
    if words.iter().any(|word| f32::from_bits(*word).is_nan()) {
        return Some(false);
    }
    if [left, top, width, height].iter().any(|edge| edge.abs() > FARTHEST) {
        return None;
    }
    Some(width >= 0.0 && height >= 0.0 && near >= 0.0 && near <= far && far <= 1.0)
}

/// 切り抜き (左・上・右・下の語) を受けるか。
///
/// # 契約
/// - 後: 右が左以上で下が上以上なら真 @test(sake::guests d3d11swap::the_default_host_matches_windows) @kani(d3d11_scissors)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub const fn scissor(rect: [u32; 4]) -> bool {
    let [left, top, right, bottom] = rect;
    left.cast_signed() <= right.cast_signed() && top.cast_signed() <= bottom.cast_signed()
}

/// D3D10_VIEWPORT (左・上の符号付き整数、幅・高さの整数、深さの float) を、D3D11 の float の並びにする。
///
/// # 契約
/// - 後: 整数は最も近い float。32769 以下の大きさは同じ値 @test(tests::a_ten_viewport_survives_the_round_trip)
///
/// 篩型で絞らない: 語はどの値でも (写すだけ)
#[must_use]
pub fn from_ten(viewport: [u32; 6]) -> [u32; 6] {
    let [left, top, width, height, near, far] = viewport;
    let signed = |word: u32| nearest_f32(i64::from(word.cast_signed())).to_bits();
    let unsigned = |word: u32| nearest_f32(i64::from(word)).to_bits();
    [signed(left), signed(top), unsigned(width), unsigned(height), near, far]
}

/// D3D11 の float の並びを D3D10_VIEWPORT にする。
///
/// # 契約
/// - 後: 左・上・幅・高さは 0 へ向かって切り捨てた整数 @test(tests::a_ten_viewport_survives_the_round_trip)
///
/// 篩型で絞らない: 語はどの値でも (写すだけ)
#[must_use]
pub fn to_ten(viewport: [u32; 6]) -> [u32; 6] {
    let [left, top, width, height, near, far] = viewport;
    let whole = |word: u32| trunc_i32(f32::from_bits(word)).cast_unsigned();
    [whole(left), whole(top), whole(width), whole(height), near, far]
}

#[cfg(test)]
mod tests;
