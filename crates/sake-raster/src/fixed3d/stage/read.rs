//! 段のテクスチャを、種類ごとの座標で読む。

use super::Varied;
use super::super::color::Rgba;
use super::super::texture::{Body, Sums, Texture};
use crate::single::narrow;

/// 段 `stage` の立方体の向き。
pub(super) fn toward<V: Varied>(input: &V, stage: usize) -> [f32; 3] {
    let [u, v] = input.coordinates(stage).map(narrow);
    [u, v, input.third(stage)]
}

/// 段 `stage` のテクスチャ `texture` の、画素の座標の標本。
pub(super) fn read<V: Varied>(texture: &Texture<'_>, input: &V, stage: usize, sums: Sums) -> Rgba {
    match &texture.body {
        Body::Cube(_) => texture.sample_toward(toward(input, stage), || input.around(stage), sums),
        Body::Volume(solid) => {
            let [u, v] = input.coordinates(stage);
            texture.sample_solid(solid, [u, v, f64::from(input.third(stage))], (|| input.footprint(stage), || input.around(stage)), sums)
        }
        Body::Flat => texture.sample(input.coordinates(stage), || input.footprint(stage), sums),
    }
}
