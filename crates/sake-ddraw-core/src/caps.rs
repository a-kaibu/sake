//! Direct3D 6 までの装置の能力の記述 (D3DDEVICEDESC、63 語)。
//!
//! 記述は版ごとに長さだけが違い、先頭の大きさの語のほかは同じ並びの頭から写す (kikizake の D3D7.ENUM: Windows の記録の enum-1・enum-2・enum-3)。
//! ソフトウェアの装置の能力はどの機械でも同じ。HAL の能力は D3DDEVICEDESC7 と同じ値を、別の並びに置いたもの (記録の enum-3 と enum-7)。

use sake_num::Clamped;

use crate::devices::{Edition, Rasterizer};

/// D3DDEVICEDESC の語の数 (Direct3D 6 の全部)。
pub const WORDS: usize = 63;

/// ソフトウェアの装置の、ハードウェアの能力 (何も無い)。先頭は大きさの語。
#[rustfmt::skip]
const NOTHING: [u32; WORDS] = [0, 0, 0, 0, 8, 0, 0, 0x10, 0, 0, 0, 0x38, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x38, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
/// HAL の、ソフトウェアの能力。
#[rustfmt::skip]
const HAL_SOFTWARE: [u32; WORDS] = [0, 0x1f, 0, 1, 8, 1, 1, 0x10, 0xf, 1, 0, 0x38, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x38, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x400, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
/// Ramp の能力 (Direct3D 5 までの 51 語)。
#[rustfmt::skip]
const RAMP: [u32; WORDS] = [0, 0x7df, 1, 0x55b, 8, 1, 1, 0x10, 0xf, 2, 0, 0x38, 0x70, 0x51, 0xff, 0, 0, 0, 0xa145, 0xb, 5, 0x42, 1, 4, 4, 0x38, 0x70, 0x51, 0xff, 0, 0, 0, 0xa145, 0xb, 5, 0x42, 1, 4, 4, 0xf00, 0x400, 0, 0x7e5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
/// RGB と MMX の能力 (Direct3D 5 までの 51 語)。
#[rustfmt::skip]
const EARLY: [u32; WORDS] = [0, 0x7df, 2, 0x55b, 8, 1, 1, 0x10, 0xf, 1, 0, 0x38, 0x70, 0x1d1, 0xff, 0, 0, 0, 0x000c_a28a, 0xb, 0x1f, 0x42, 1, 4, 4, 0x38, 0x70, 0x1d1, 0xff, 0, 0, 0, 0x000c_a28a, 0xb, 0x1f, 0x42, 1, 4, 4, 0xf00, 0x400, 0, 0x7e5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
/// RGB の能力 (Direct3D 6)。
#[rustfmt::skip]
const SIXTH: [u32; WORDS] = [0, 0x7ff, 2, 0x551, 8, 1, 1, 0x10, 0xf, 1, 0, 0x38, 0x70, 0x0001_21f7, 0xff, 0x1fff, 0x7ff, 0xff, 0x000c_528a, 0xdf, 0x0303_033f, 0xcf, 0x1f, 4, 4, 0x38, 0x70, 0x0001_21f7, 0xff, 0x1fff, 0x7ff, 0xff, 0x000c_528a, 0xdf, 0x0303_033f, 0xcf, 0x1f, 4, 4, 0xf00, 0x400, 0, 0x7e5, 1, 1, 0x400, 0x400, 0, 0, 0, 0, 0x100, 0, 1, 0xc700_0000, 0xc700_0000, 0x46ff_fe00, 0x46ff_fe00, 0, 0xff, 2, 0x78ff, 0x0002_0002];

/// `words` の `from` 語目から `count` 語 (足りなければあるだけ)。
fn span(words: &[u32], from: usize, count: usize) -> Vec<u32> {
    words.iter().skip(from).take(count).copied().collect()
}

/// 装置 `rasterizer` のハードウェアの能力の語。
///
/// HAL は `hal` (D3DDEVICEDESC7) の値を D3DDEVICEDESC の並びに置いたもの、ほかは何も無い能力。先頭の大きさの語は 0
#[must_use]
pub fn hardware(rasterizer: Rasterizer, hal: &[u8]) -> Vec<u32> {
    match rasterizer {
        Rasterizer::Ramp | Rasterizer::Rgb | Rasterizer::Mmx => NOTHING.to_vec(),
        Rasterizer::Hal | Rasterizer::Tnl => {
            let caps: Vec<u32> = hal.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
            // 旗 (0x1e3)・色の型 (RGB)・装置の能力。変換と光の能力は持たず、切り取りだけができる。
            let mut words = vec![0, 0x1e3, 2];
            words.extend(span(&caps, 0, 1));
            words.extend([0, 0, 1, 0, 0, 0, 0]);
            // 線と三角形の能力、描画先と深度の深さ、実行バッファの大きさ (0)、頂点の数。
            words.extend(span(&caps, 1, 30));
            words.extend([0, 0x400]);
            // テクスチャの大きさ、点描の大きさ (0)、繰り返しから段の数まで。
            words.extend(span(&caps, 31, 4));
            words.extend([0; 4]);
            words.extend(span(&caps, 35, 12));
            words
        }
    }
}

/// 装置 `rasterizer` の、版 `edition` でのソフトウェアの能力の語。
///
/// Windows の記録の値。先頭の大きさの語は 0
#[must_use]
pub const fn software(rasterizer: Rasterizer, edition: Edition) -> &'static [u32; WORDS] {
    match (rasterizer, edition) {
        (Rasterizer::Ramp, _) => &RAMP,
        (Rasterizer::Rgb | Rasterizer::Mmx, Edition::First { .. } | Edition::Second) => &EARLY,
        (Rasterizer::Rgb | Rasterizer::Mmx, Edition::Third) => &SIXTH,
        (Rasterizer::Hal | Rasterizer::Tnl, _) => &HAL_SOFTWARE,
    }
}

/// 能力の語 `words` の、Direct3D 6 の記述のバイト列。先頭の語は大きさ (252)。
#[must_use]
pub fn record(words: &[u32]) -> Vec<u8> {
    record_of(words, WORDS)
}

/// 能力の語 `words` の、`count` 語の記述のバイト列。先頭の語は大きさ。
#[must_use]
pub fn record_of(words: &[u32], count: usize) -> Vec<u8> {
    let size = u32::clamped(count.saturating_mul(4));
    let mut out = size.to_le_bytes().to_vec();
    out.extend(words.iter().take(count).skip(1).flat_map(|word| word.to_le_bytes()));
    out
}

#[cfg(test)]
mod tests;
