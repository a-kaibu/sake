//! 画素の色の混ぜと、アルファの試験。

use sake_save::Save;
use super::*;

/// 元のアルファ `alpha` (1 が全て) が、アルファの試験の下限 `floor` に足りるか。
///
/// # 契約
/// - 後: 試験が無いか、8 ビットへ丸める前の `alpha` が下限の [`share`] 以上なら真 @test(sake::guests d3d9pal::the_default_host_matches_windows)
pub(super) fn enough(alpha: f32, floor: Option<u8>) -> bool {
    floor.is_none_or(|floor| alpha >= share(floor))
}

/// 色 `dye` を掛けたテクセルのアルファが、下限 `floor` の試験に足りるか ([`enough`]) を、テクセルのアルファの値の番号で引く表。
///
/// # 契約
/// - 後: 番号の値をアルファに持つテクセルの [`Dye::faded`] の [`enough`] @test(tested_texels_match_the_single_precision_alphas)
pub(super) fn passing(dye: Dye, floor: u8) -> [bool; 256] {
    let mut table = [false; 256];
    for (value, drawn) in (0..=u8::MAX).zip(&mut table) {
        *drawn = enough(dye.opacity(share(value)), Some(floor));
    }
    table
}

/// 8 ビットの値の、1 を全てとする単精度の割合。
///
/// # 契約
/// - 後: 255 で割った最も近い単精度の値 @test(sake::guests d3d9shade::the_default_host_matches_windows)
pub(super) fn share(value: u8) -> f32 {
    f32::from(value) / 255.0
}

/// 四つの値の [`share`]。
///
/// # 契約
/// - 後: 一つずつの [`share`] @test(sake::guests d3d9shade::the_default_host_matches_windows)
pub(in crate::drawing) fn shares(color: Channels<u8>) -> Channels<f32> {
    color.map(share)
}

/// 色 `source` (1 が全て) を、先の画素 `under` に `blend` で混ぜた四つの値。
///
/// # 契約
/// - 後: 単精度で混ぜて 255 を掛け、最も近い整数 (二つあれば偶数) へ丸めて 0 から 255 で止めた値 @test(sake::guests d3d9shade::the_default_host_matches_windows) @test(sake::guests d3d9draw::the_default_host_matches_windows)
pub(super) fn blended(source: Channels<f32>, blend: Blend, under: Channels<u8>) -> Channels<u8> {
    let [_, _, _, alpha] = source;
    let mut made = [0; 4];
    for ((made, value), below) in made.iter_mut().zip(source).zip(shares(under)) {
        *made = nearest_byte(blend_share(blend, value, alpha, below));
    }
    made
}

/// 元の値 `value` をアルファ `alpha` で先の値 `below` に `blend` で混ぜた値 (どれも 1 が全て)。
///
/// # 契約
/// - 後: 単精度の積と和 @test(sake::guests d3d9shade::the_default_host_matches_windows)
pub(super) fn blend_share(blend: Blend, value: f32, alpha: f32, below: f32) -> f32 {
    match blend {
        Blend::Replace => value,
        Blend::Sum => value + below,
        Blend::Over => value * alpha + below * (1.0 - alpha),
        Blend::Glow => value * alpha + below,
        Blend::Veil => value * (1.0 - alpha) + below * alpha,
    }
}

/// 割合 `share` (1 が全て) の 8 ビットの値。
///
/// # 契約
/// - 後: 255 を掛けて 0 から 255 で止め、最も近い整数 (二つあれば偶数) へ丸めた値 @test(sake::guests d3d9shade::the_default_host_matches_windows)
pub(in crate::drawing) fn nearest_byte(share: f32) -> u8 {
    // 2^23 を足すと小数部が最も近い整数 (半分は偶数) へ丸まり、仮数の下の 8 ビットが答えになる。
    ((share * 255.0).clamp(0.0, 255.0) + 8_388_608.0).to_bits().to_le_bytes()[0]
}

/// 描く先との混ぜ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Blend {
    /// 元の色で置き換える。
    Replace,
    /// 元の色と先の色の和 (ONE, ONE)。
    Sum,
    /// 元の色をアルファの割合だけ重ねる (SRCALPHA, INVSRCALPHA)。
    Over,
    /// 元の色のアルファ倍と先の色の和 (SRCALPHA, ONE)。
    Glow,
    /// 先の色を元のアルファの割合だけ残す (INVSRCALPHA, SRCALPHA)。
    Veil,
}
