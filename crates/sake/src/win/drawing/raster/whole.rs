//! 端数の無いテクセル一つの画素: 等倍で描く絵の、ほとんどの画素。値は [`super::blended`] の単精度の計算と同じで、割る数が
//! 255 だけになるので 16 ビットの整数で求まる。色を掛けない組は全て (足す色も入れた 2^32 通りを) 照らし合わせた。
//!
//! 16 ビットの中で終わるので、[`row`] の周はコンパイラが 8 つの値ずつの SIMD の命令にする。色を掛けると整数の計算とまれに違うので、
//! その並びは同じ単精度の式を 4 つの値ずつの SIMD の命令で求める ([`dyed`])。
//!
//! アルファのある描く先 (A8R8G8B8) の混ぜもここに置く: 実機は元の色を先に 8 ビットへ丸め、16 ビットの整数の掛け算で混ぜる
//! (guest/d3d9shade.golden の texture の面の全体のハッシュと一致)。

use super::{Blend, Channels, Dye, blend_share, nearest_byte, shares};

/// 一度に混ぜる画素の数。
pub(super) const RUN: usize = 64;

/// 比 `part` / 255 を最も近い整数へ丸めた値。255 は奇数なので、ちょうど半分の端数は無い。
///
/// # 契約
/// - 前: `part` は 255 × 255 を超えない @caller
/// - 後: 最も近い整数 @kani(d3d9_whole_rounding)
///
/// 篩型で絞らない: 255 で割る代わりのシフトの正しさはビット演算で、篩型に載らない
#[flux_rs::spec(fn(u16) -> u8)]
pub(super) const fn nearest(part: u16) -> u8 {
    let part = part.wrapping_add(128);
    let [_, made] = part.wrapping_add(part >> 8).to_le_bytes();
    made
}

/// 二つの 8 ビットの値の積。
///
/// # 契約
/// - 後: 正確な積 (16 ビットに収まる) @test(whole_texels_match_the_single_precision_colors)
///
/// 篩型で絞らない: 値はどれも 8 ビット
#[flux_rs::spec(fn(u8, u8) -> u16)]
fn times(a: u8, b: u8) -> u16 {
    u16::from(a).wrapping_mul(u16::from(b))
}

/// テクセルの並び `texels` に `dye` を足して、同じ位置の先の画素 `pixels` に `blend` で混ぜる。`alpha` は、先の面の四つ目のバイトが
/// アルファか。
///
/// # 契約
/// - 後: 両方の並びの続く所まで、アルファの無い面は単精度の計算 ([`Dye::on`] と [`super::blended`]) と同じ値で四つ目のバイトは 0、アルファのある面は元の色を置き換えで求めてから [`layered`] で混ぜた値 @test(whole_texels_match_the_single_precision_colors) @test(sake::guests d3d9frame::the_default_host_matches_windows)
/// - 変える: pixels
///
/// 篩型で絞らない: 値はどれも 8 ビット (短い並びの所で止まる)
#[flux_rs::spec(fn(&Dye, Blend, bool, &[[u8; _]], &mut [[u8; _]]))]
pub(super) fn row(dye: &Dye, blend: Blend, alpha: bool, texels: &[Channels<u8>], pixels: &mut [Channels<u8>]) {
    if !matches!(dye.tint, [u8::MAX, u8::MAX, u8::MAX, 0 | u8::MAX]) {
        for (texels, pixels) in texels.chunks(RUN).zip(pixels.chunks_mut(RUN)) {
            if alpha {
                let mut colors = [[0; 4]; RUN];
                dyed(dye, Blend::Replace, texels, &mut colors);
                let plain = Dye { tint: [u8::MAX; 4], glow: [0; 4] };
                row(&plain, blend, alpha, colors.get(..texels.len()).unwrap_or_default(), pixels);
            } else {
                dyed(dye, blend, texels, pixels);
                clear(texels.len(), pixels);
            }
        }
        return;
    }
    match (blend, alpha) {
        (Blend::Replace, _) => mixed(dye, texels, pixels, |source, _, _| source),
        (Blend::Sum, _) => mixed(dye, texels, pixels, |source, _, under| source.saturating_add(under)),
        (Blend::Over, false) => mixed(dye, texels, pixels, |source, alpha, under| nearest(times(source, alpha).wrapping_add(times(under, !alpha)))),
        (Blend::Glow, false) => mixed(dye, texels, pixels, |source, alpha, under| nearest(times(source, alpha)).saturating_add(under)),
        (Blend::Veil, false) => mixed(dye, texels, pixels, |source, alpha, under| nearest(times(source, !alpha).wrapping_add(times(under, alpha)))),
        (Blend::Over, true) => mixed(dye, texels, pixels, |source, alpha, under| layer(source, under, alpha, true)),
        (Blend::Glow, true) => mixed(dye, texels, pixels, |source, alpha, under| layer(source, under, alpha, false)),
        (Blend::Veil, true) => mixed(dye, texels, pixels, |source, alpha, under| layer(under, source, alpha, true)),
    }
    if !alpha {
        clear(texels.len(), pixels);
    }
}

/// アルファの試験をする [`row`]: テクセルのアルファの値で引いた `drawn` が偽の画素は変えない。
///
/// # 契約
/// - 後: 両方の並びの続く所まで、`drawn` が真の画素は [`row`] の値、偽の画素は前のまま @test(tested_texels_match_the_single_precision_alphas) @test(sake::guests d3d9pal::the_default_host_matches_windows)
/// - 変える: pixels
///
/// 篩型で絞らない: 値はどれも 8 ビット (短い並びの所で止まる)
#[flux_rs::spec(fn(&Dye, Blend, bool, &[bool; _], &[[u8; _]], &mut [[u8; _]]))]
pub(super) fn tested(dye: &Dye, blend: Blend, alpha: bool, drawn: &[bool; 256], texels: &[Channels<u8>], pixels: &mut [Channels<u8>]) {
    for (texels, pixels) in texels.chunks(RUN).zip(pixels.chunks_mut(RUN)) {
        let mut unders = [[0; 4]; RUN];
        for (under, pixel) in unders.iter_mut().zip(pixels.iter()) {
            *under = *pixel;
        }
        row(dye, blend, alpha, texels, pixels);
        for ((pixel, [_, _, _, own]), under) in pixels.iter_mut().zip(texels).zip(unders) {
            if !drawn.get(usize::from(*own)).copied().unwrap_or_default() {
                *pixel = under;
            }
        }
    }
}

/// 画素 `pixels` の初めの `len` 個の四つ目のバイトを 0 にする。
///
/// # 契約
/// - 後: 他のバイトと残りの画素は同じ @test(whole_texels_match_the_single_precision_colors)
/// - 変える: pixels
///
/// 篩型で絞らない: 数はどの値でも (並びの終わりで止まる)
#[flux_rs::spec(fn(usize, &mut [[u8; _]]))]
fn clear(len: usize, pixels: &mut [Channels<u8>]) {
    for pixel in pixels.iter_mut().take(len) {
        let [blue, green, red, _] = *pixel;
        *pixel = [blue, green, red, 0];
    }
}

/// テクセルの並び `texels` に `dye` を掛けて足し、同じ位置の先の画素 `pixels` に `blend` で混ぜる。
///
/// # 契約
/// - 後: 両方の並びの続く所まで、単精度の [`Dye::on`] と [`super::blended`] と同じ値 @test(whole_texels_match_the_single_precision_colors) @test(sake::guests d3d9shade::the_default_host_matches_windows)
/// - 変える: pixels
///
/// 篩型で絞らない: 値はどれも 8 ビット (短い並びの所で止まる)
#[flux_rs::spec(fn(&Dye, Blend, &[[u8; _]], &mut [[u8; _]]))]
fn dyed(dye: &Dye, blend: Blend, texels: &[Channels<u8>], pixels: &mut [Channels<u8>]) {
    match blend {
        Blend::Replace => blent(dye, texels, pixels, |value, alpha, below| blend_share(Blend::Replace, value, alpha, below)),
        Blend::Sum => blent(dye, texels, pixels, |value, alpha, below| blend_share(Blend::Sum, value, alpha, below)),
        Blend::Over => blent(dye, texels, pixels, |value, alpha, below| blend_share(Blend::Over, value, alpha, below)),
        Blend::Glow => blent(dye, texels, pixels, |value, alpha, below| blend_share(Blend::Glow, value, alpha, below)),
        Blend::Veil => blent(dye, texels, pixels, |value, alpha, below| blend_share(Blend::Veil, value, alpha, below)),
    }
}

/// [`dyed`] の、混ぜ方 `each` ごとの周。
///
/// # 契約
/// - 後: 両方の並びの続く所まで、先の値は `each(元の割合, 元のアルファ, 先の割合)` を 8 ビットへ丸めた値 @test(whole_texels_match_the_single_precision_colors)
/// - 変える: pixels
///
/// 篩型で絞らない: 値はどれも 8 ビット (短い並びの所で止まる)
#[flux_rs::spec(fn<F>(&Dye, &[[u8; _]], &mut [[u8; _]], F))]
fn blent<F: Fn(f32, f32, f32) -> f32>(dye: &Dye, texels: &[Channels<u8>], pixels: &mut [Channels<u8>], each: F) {
    let (tints, glows) = ([shares(dye.tint); RUN], [shares(dye.glow); RUN]);
    for (texels, pixels) in texels.chunks(RUN).zip(pixels.chunks_mut(RUN)) {
        let (mut sources, mut alphas, mut unders) = ([[0.0f32; 4]; RUN], [[0.0f32; 4]; RUN], [[0.0f32; 4]; RUN]);
        for (((source, under), texel), pixel) in sources.iter_mut().zip(&mut unders).zip(texels).zip(pixels.iter()) {
            *source = shares(*texel);
            *under = shares(*pixel);
        }
        for ((value, tint), glow) in sources.as_flattened_mut().iter_mut().zip(tints.as_flattened()).zip(glows.as_flattened()) {
            let lit = *value * tint + glow;
            *value = if lit > 1.0 { 1.0 } else { lit };
        }
        for (alphas, [_, _, _, alpha]) in alphas.iter_mut().zip(&sources) {
            *alphas = [*alpha; 4];
        }
        let mut made = [[0; 4]; RUN];
        for (((made, source), alpha), under) in made.as_flattened_mut().iter_mut().zip(sources.as_flattened()).zip(alphas.as_flattened()).zip(unders.as_flattened()) {
            *made = nearest_byte(each(*source, *alpha, *under));
        }
        for ((pixel, _), made) in pixels.iter_mut().zip(texels).zip(made) {
            *pixel = made;
        }
    }
}

/// テクセルの並び `texels` に `dye` を足した四つの値ずつと、そのアルファ、先の値に `each` を当てる。
///
/// # 契約
/// - 前: `dye` の掛ける値は、色が 255、アルファが 0 か 255 @caller
/// - 後: 両方の並びの続く所まで、先の値は `each(元の値, 元のアルファ, 先の値)` (元の四つ目の値はアルファ) @test(whole_texels_match_the_single_precision_colors)
/// - 変える: pixels
///
/// 篩型で絞らない: 値はどれも 8 ビット (短い並びの所で止まる)
#[flux_rs::spec(fn<F>(&Dye, &[[u8; _]], &mut [[u8; _]], F))]
fn mixed<F: Fn(u8, u8, u8) -> u8>(dye: &Dye, texels: &[Channels<u8>], pixels: &mut [Channels<u8>], each: F) {
    let ([.., kept], [glow_blue, glow_green, glow_red, glow]) = (dye.tint, dye.glow);
    for (texels, pixels) in texels.chunks(RUN).zip(pixels.chunks_mut(RUN)) {
        let (mut sources, mut alphas) = ([[0; 4]; RUN], [[0; 4]; RUN]);
        for ((source, alphas), texel) in sources.iter_mut().zip(&mut alphas).zip(texels) {
            let [blue, green, red, own] = *texel;
            // 掛ける値は 0 か 255 なので、積は論理積。
            let alpha = (own & kept).saturating_add(glow);
            *source = [blue.saturating_add(glow_blue), green.saturating_add(glow_green), red.saturating_add(glow_red), alpha];
            *alphas = [alpha; 4];
        }
        // 長さの決まった並びの上で混ぜると、周の全てが SIMD の命令になる。余りの値は書き戻さない。
        let mut unders = [[0; 4]; RUN];
        for (under, pixel) in unders.iter_mut().zip(pixels.iter()) {
            *under = *pixel;
        }
        for (value, (source, alpha)) in unders.as_flattened_mut().iter_mut().zip(sources.as_flattened().iter().zip(alphas.as_flattened())) {
            *value = each(*source, *alpha, *value);
        }
        for ((pixel, _), made) in pixels.iter_mut().zip(texels).zip(unders) {
            *pixel = made;
        }
    }
}

/// 8 ビットの値 `source` と `under` を、アルファ `alpha` の割合で混ぜた A8R8G8B8 の面の値。`fades` なら先の値を残りの割合だけ残す。
///
/// # 契約
/// - 後: 値を 256 倍、割合を 257 倍した 16 ビットどうしの積の上の 16 ビットの和を、256 分の 1 へ四捨五入して 255 で止めた値。`fades` なら透けない色は `source`、透明な色は `under` で、正確な値との差は 1 より小さい @kani(d3d9_layered_values) @test(layered_values_stay_next_to_the_exact_ones) @test(sake::guests d3d9shade::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれも 8 ビット
#[flux_rs::spec(fn(u8, u8, u8, bool) -> u8)]
pub(super) fn layer(source: u8, under: u8, alpha: u8, fades: bool) -> u8 {
    // 256 倍と 257 倍の積の上の 16 ビット。
    let high = |value: u8, share: u8| times(value, share).wrapping_add(times(value, share) >> 8);
    let kept = if fades { high(under, !alpha) } else { u16::from_le_bytes([0, under]) };
    let [_, made] = high(source, alpha).saturating_add(kept).saturating_add(128).to_le_bytes();
    made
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
        (Blend::Over, u8::MAX) | (Blend::Veil, 0) => return source,
        (Blend::Over | Blend::Glow, 0) | (Blend::Veil, u8::MAX) => return under,
        (Blend::Over | Blend::Glow | Blend::Veil | Blend::Replace | Blend::Sum, _) => {}
    }
    let mut made = source;
    for (made, under) in made.iter_mut().zip(under) {
        *made = match blend {
            Blend::Replace => *made,
            Blend::Sum => made.saturating_add(under),
            Blend::Over => layer(*made, under, alpha, true),
            Blend::Glow => layer(*made, under, alpha, false),
            Blend::Veil => layer(under, *made, alpha, true),
        };
    }
    made
}
