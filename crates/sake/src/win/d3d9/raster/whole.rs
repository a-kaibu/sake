//! 端数の無いテクセル一つの画素: 等倍で描く絵の、ほとんどの画素。値は [`super::blended`] の単精度の計算と同じで、割る数が
//! 255 の冪だけになるので 32 ビットの整数で求まる。色を掛けない組は全て (足す色も入れた 2^32 通りを) 照らし合わせた。
//!
//! アルファのある描く先 (A8R8G8B8) の混ぜもここに置く: 実機は元の色を先に 8 ビットへ丸め、16 ビットの整数の掛け算で混ぜる
//! (guest/d3d9shade.golden の texture の面の全体のハッシュと一致)。

use super::{Blend, Channels, Dye};

/// 色を 255 分の値で持つときの、混ぜた後の分母 (255 × 255)。奇数なので、ちょうど半分の端数は無い。
const SCALE: u32 = 255 * 255;

/// 比 `part / SCALE` を最も近い整数へ丸めて 255 で止める。
///
/// # 契約
/// - 後: 最も近い整数と 255 の小さい方 @kani(d3d9_whole_rounding)
///
/// 篩型で絞らない: 比はどの値でも (255 で止まる)
#[flux_rs::spec(fn(u32) -> u8)]
pub(super) const fn nearest(part: u32) -> u8 {
    let rounded = part.saturating_add(SCALE / 2) / SCALE;
    if rounded < 255 { rounded.to_le_bytes()[0] } else { u8::MAX }
}

/// テクセル `texel` に `dye` を足して、先の画素 `under` に `blend` で混ぜた四つの値。
///
/// # 契約
/// - 前: `dye` の掛ける色は 255 (掛けない) @caller
/// - 後: 単精度の計算 ([`Dye::on`] と [`super::blended`]) と同じ値 @test(whole_texels_match_the_single_precision_colors)
///
/// 篩型で絞らない: 値はどれも 8 ビット
#[flux_rs::spec(fn(&Dye, [u8; _], Blend, [u8; _]) -> [u8; _])]
pub(super) fn paint(dye: &Dye, texel: Channels<u8>, blend: Blend, under: Channels<u8>) -> Channels<u8> {
    let [blue, green, red, own] = texel;
    let alpha = u32::from(dye.alpha.unwrap_or(own));
    let [glow_blue, glow_green, glow_red, _] = dye.glow;
    let lit = |value: u8, glow: u8| u32::from(value.saturating_add(glow)).saturating_mul(255);
    let parts = [lit(blue, glow_blue), lit(green, glow_green), lit(red, glow_red), alpha.saturating_mul(255)];
    // 元の色の割合と先の色の割合 (255 が全て)。
    let (above, below) = match blend {
        Blend::Replace => (255, 0),
        Blend::Sum => (255, 255),
        Blend::Over => (alpha, 255u32.saturating_sub(alpha)),
        Blend::Glow => (alpha, 255),
    };
    let mut made = [0; 4];
    for ((made, part), under) in made.iter_mut().zip(parts).zip(under) {
        *made = nearest(part.saturating_mul(above).saturating_add(u32::from(under).saturating_mul(255).saturating_mul(below)));
    }
    made
}

/// 8 ビットの値 `source` と `under` を、アルファ `alpha` の割合で混ぜた A8R8G8B8 の面の値。`fades` なら先の値を残りの割合だけ残す。
///
/// # 契約
/// - 後: 値を 256 倍、割合を 257 倍した 16 ビットどうしの積の上の 16 ビットの和を、256 分の 1 へ四捨五入して 255 で止めた値。`fades` なら透けない色は `source`、透明な色は `under` で、正確な値との差は 1 より小さい @kani(d3d9_layered_values) @test(layered_values_stay_next_to_the_exact_ones) @test(sake::guests d3d9shade::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれも 8 ビット
#[flux_rs::spec(fn(u8, u8, u8, bool) -> u8)]
pub(super) fn layer(source: u8, under: u8, alpha: u8, fades: bool) -> u8 {
    let share = u32::from(alpha).saturating_mul(257);
    let high = |value: u8, share: u32| u32::from(value).saturating_mul(256).saturating_mul(share) >> 16;
    let kept = if fades { high(under, 65_535u32.saturating_sub(share)) } else { u32::from(under).saturating_mul(256) };
    let [_, made, over, _] = high(source, share).saturating_add(kept).saturating_add(128).to_le_bytes();
    if over == 0 { made } else { u8::MAX }
}

/// 8 ビットの色 `source` を、A8R8G8B8 の面の画素 `under` に `blend` で混ぜた画素。
///
/// # 契約
/// - 後: 置き換えと和は 8 ビットの値の置き換えと 255 で止めた和、割合を掛ける混ぜは四つの値とも [`layer`] @test(sake::guests d3d9shade::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれも 8 ビット
#[flux_rs::spec(fn([u8; _], Blend, [u8; _]) -> [u8; _])]
pub(super) fn layered(source: Channels<u8>, blend: Blend, under: Channels<u8>) -> Channels<u8> {
    let [_, _, _, alpha] = source;
    // 透けない色と透明な色の混ぜは、混ぜる前の値のまま ([`layer`])。絵のほとんどの画素。
    match (blend, alpha) {
        (Blend::Over, u8::MAX) => return source,
        (Blend::Over | Blend::Glow, 0) => return under,
        (Blend::Over | Blend::Glow | Blend::Replace | Blend::Sum, _) => {}
    }
    let mut made = source;
    for (made, under) in made.iter_mut().zip(under) {
        *made = match blend {
            Blend::Replace => *made,
            Blend::Sum => made.saturating_add(under),
            Blend::Over => layer(*made, under, alpha, true),
            Blend::Glow => layer(*made, under, alpha, false),
        };
    }
    made
}
