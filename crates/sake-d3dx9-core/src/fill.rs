//! D3DXFillTexture が関数に渡す位置と、関数の返した色を画素にする計算 (guest/d3dxfill.golden)。

use sake_geom::{Point, Size};
use sake_num::Clamped as _;
use sake_raster::single::nearest_f32;

use crate::load::{At, Format, Precision, bias};

/// 関数に渡す二つの D3DXVECTOR2。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// 画素の中心の、段の大きさを 1 とした位置。
    pub coordinate: [f32; 2],
    /// 一画素の大きさ。
    pub texel: [f32; 2],
}

/// 大きさ `level` の段の画素 `at` に渡すもの。掛け算と割り算は単精度。
///
/// # 契約
/// - 前: `at` は `level` の中 @caller
/// - 後: 一画素の大きさは 1 / 辺、位置は (番号 + 1/2) にそれを掛けた値 @test(samples_are_texel_centres)
#[must_use]
pub fn sample(at: Point<u32>, level: Size<u32>) -> Sample {
    let along = |index: u32, side: u32| {
        let texel = 1.0 / nearest_f32(i64::from(side));
        ((nearest_f32(i64::from(index)) + 0.5) * texel, texel)
    };
    let (x, width) = along(at.x, level.width);
    let (y, height) = along(at.y, level.height);
    Sample { coordinate: [x, y], texel: [width, height] }
}

/// D3DXVECTOR4 のバイト数。
pub const VECTOR: u32 = 16;

/// 一行 `width` 画素の色の置き場のバイト数。`width` が 0 か 4 GiB を超えるなら無い。
///
/// # 契約
/// - 後: `width` の [`VECTOR`] 倍 @test(the_colour_buffer_holds_one_vector_per_pixel)
#[must_use]
pub const fn colors_length(width: u32) -> Option<u32> {
    match width.checked_mul(VECTOR) {
        Some(0) | None => None,
        length @ Some(_) => length,
    }
}

/// 成分を 0 から 1 に止める。NaN は 1 (Windows の答え)。
pub(crate) const fn saturated(value: f32) -> f32 {
    if value.is_nan() { 1.0 } else { value.clamp(0.0, 1.0) }
}

/// 段の上から `y` 行目に関数の書いた D3DXVECTOR4 (赤・緑・青・アルファ) の列を、形式 `format` の画素の並びにする。成分を止めてから、
/// 輝度を作り、順序ディザで丸める。
///
/// # 契約
/// - 前: `vectors` は 16 バイトの倍数で、一行分 @caller
/// - 後: ベクトル一つにつき [`Format::bytes`] バイト @test(a_row_has_one_pixel_per_vector)
#[must_use]
pub fn row(format: Format, y: u32, vectors: &[u8]) -> Vec<u8> {
    let bytes = usize::from(format.bytes().to_le_bytes()[0]);
    let (vectors, _) = vectors.as_chunks::<16>();
    let width = u32::clamped(vectors.len());
    let mut row = Vec::with_capacity(vectors.len().saturating_mul(bytes));
    for (x, vector) in (0u32..).zip(vectors) {
        let mut color = [0.0f32; 4];
        for (to, from) in color.iter_mut().zip(vector.as_chunks::<4>().0) {
            *to = saturated(f32::from_le_bytes(*from));
        }
        let [red, green, blue, alpha] = color;
        row.extend(format.encode([alpha, red, green, blue], bias(true, At { x, y, z: 0 }, width), Precision::Double).into_iter().take(bytes));
    }
    row
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn samples_are_texel_centres((width, x) in (1u32..4096).prop_flat_map(|side| (Just(side), 0..side)), (height, y) in (1u32..4096).prop_flat_map(|side| (Just(side), 0..side))) {
            let given = sample(Point { x, y }, Size { width, height });
            let [across, down] = given.coordinate;
            prop_assert!(across > 0.0 && across < 1.0 && down > 0.0 && down < 1.0);
            let back = |coordinate: f32, texel: f32| (coordinate / texel).floor();
            prop_assert_eq!(back(across, given.texel[0]), nearest_f32(i64::from(x)));
            prop_assert_eq!(back(down, given.texel[1]), nearest_f32(i64::from(y)));
        }

        #[test]
        fn the_colour_buffer_holds_one_vector_per_pixel(width in any::<u32>()) {
            let whole = u64::from(width).checked_mul(16).filter(|length| *length != 0).and_then(|length| u32::try_from(length).ok());
            prop_assert_eq!(colors_length(width), whole);
        }

        #[test]
        fn a_row_has_one_pixel_per_vector(vectors in proptest::collection::vec(any::<[u8; 16]>(), 0..8)) {
            for format in [Format::A8, Format::R5G6B5, Format::A8R8G8B8, Format::A16B16G16R16] {
                let made = row(format, 1, vectors.as_flattened());
                let pixel = usize::try_from(format.bytes()).unwrap();
                prop_assert_eq!(Some(made.len()), vectors.len().checked_mul(pixel));
            }
        }
    }
}
