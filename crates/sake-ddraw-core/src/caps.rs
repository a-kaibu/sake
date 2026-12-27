//! Direct3D 6 までの装置の能力の記述 (D3DDEVICEDESC、63 語)。
//!
//! 記述は版ごとに長さだけが違い、先頭の大きさの語のほかは同じ並びの頭から写す (kikizake の D3D7.ENUM: Windows の記録の enum-1・enum-2・enum-3)。
//! ソフトウェアの装置の能力はどの機械でも同じ。HAL の能力は D3DDEVICEDESC7 とは違う値を返す (guest/d3d6lists.golden)。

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

/// HAL の、ハードウェアの能力 (Direct3D 6 の 63 語)。
#[rustfmt::skip]
const HAL_HARDWARE: [u32; WORDS] = [0, 0x1e3, 2, 0x000b_bff1, 0, 0, 1, 0, 0, 0, 0, 0x38, 2, 0x0033_79b0, 0xff, 0x1fff, 0x1fff, 0xff, 0x000c_528a, 0xcdd, 0x0303_073f, 0xcf, 0x1f, 0, 0, 0x38, 0x72, 0x0033_79b0, 0xff, 0x1fff, 0x1fff, 0xff, 0x000c_528a, 0xcdd, 0x0703_073f, 0xcf, 0x1f, 0, 0, 0x500, 0x700, 0, 0x400, 1, 1, 0x4000, 0x4000, 0, 0, 0, 0, 0x2000, 0x2000, 0x10, 0xccbe_bc20, 0xccbe_bc20, 0x4cbe_bc20, 0x4cbe_bc20, 0, 0xff, 8, 0x00ff_ffff, 0x0008_0008];

/// 装置 `rasterizer` のハードウェアの能力の語。先頭の大きさの語は 0。
#[must_use]
pub const fn hardware(rasterizer: Rasterizer) -> &'static [u32; WORDS] {
    match rasterizer {
        Rasterizer::Ramp | Rasterizer::Rgb | Rasterizer::Mmx => &NOTHING,
        Rasterizer::Hal | Rasterizer::Tnl => &HAL_HARDWARE,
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

/// 能力の構造 `out` の先頭 `size` バイトに、表の欄 (語の番号と値) のうち収まるものを書く。
///
/// # 契約
/// - 後: 語の全部が `size` と `out` に収まる欄だけを書き、他のバイトは変えない @kani(ddraw_caps_stay_inside)
pub fn fill(out: &mut [u8], size: usize, table: &[(usize, u32)]) {
    for &(index, value) in table {
        let Some(at) = index.checked_mul(4) else { continue };
        let Some(end) = at.checked_add(4) else { continue };
        if end <= size && let Some(slot) = out.get_mut(at..end) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
    }
}
