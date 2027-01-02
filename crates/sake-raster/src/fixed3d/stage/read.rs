//! 段のテクスチャを、種類ごとの座標で読む。

use super::Varied;
use super::super::program::Place;
use super::super::color::Rgba;
use super::super::texture::{Body, Solid, Sums, Texture};
use crate::single::narrow;

/// 段 `stage` の立方体の向き。
pub(super) fn toward<V: Varied>(input: &V, stage: usize) -> [f32; 3] {
    let [u, v] = input.coordinates(stage).map(narrow);
    [u, v, input.depthwise(stage)]
}

/// 段 `stage` のテクスチャ `texture` の、画素の座標の標本。
pub(super) fn read<V: Varied>(texture: &Texture<'_>, input: &V, stage: usize, sums: Sums) -> Rgba {
    match &texture.body {
        Body::Cube(_) => texture.sample_toward(toward(input, stage), || input.around(stage), sums),
        Body::Volume(solid) => read_solid(texture, solid, input, stage, sums),
        Body::Flat => texture.sample(input.coordinates(stage), || input.footprint(stage), sums),
    }
}

/// 段 `stage` の体積テクスチャ `texture` の、画素の座標の標本。
fn read_solid<V: Varied>(texture: &Texture<'_>, solid: &Solid<'_>, input: &V, stage: usize, sums: Sums) -> Rgba {
    let [u, v] = input.coordinates(stage);
    texture.sample_solid(solid, [u, v, f64::from(input.depthwise(stage))], (|| input.footprint(stage), || input.around(stage)), sums)
}

/// 段 `stage` の座標の初めの二つを `by` だけ動かした向き。
fn shifted<V: Varied>(input: &V, stage: usize, [du, dv]: [f64; 2]) -> [f32; 3] {
    let [u, v] = input.coordinates(stage);
    [narrow(u + du), narrow(v + dv), input.depthwise(stage)]
}

/// 画素シェーダーの読み方 `place` の、段 `stage` のテクスチャ `texture` の標本。
pub(super) fn placed<V: Varied>(texture: &Texture<'_>, input: &V, (stage, place): (usize, Place), sums: Sums) -> Rgba {
    let [u, v] = input.coordinates(stage);
    let flat = |at: [f64; 2]| texture.sample(at, || input.footprint(stage), sums);
    let cube = |direction: [f32; 3]| texture.sample_toward(direction, || input.around(stage), sums);
    let volume = |solid: &Solid<'_>, [x, y, z]: [f32; 3]| texture.sample_solid(solid, [f64::from(x), f64::from(y), f64::from(z)], (|| input.footprint(stage), || input.around(stage)), sums);
    match (&texture.body, place) {
        (Body::Volume(solid), Place::Own) => read_solid(texture, solid, input, stage, sums),
        (Body::Volume(solid), Place::Toward(direction)) => volume(solid, direction),
        (Body::Volume(solid), Place::Moved(by)) => volume(solid, shifted(input, stage, by)),
        (Body::Cube(_), Place::Own) => cube(toward(input, stage)),
        (Body::Cube(_), Place::Toward(direction)) => cube(direction),
        (Body::Cube(_), Place::Moved(by)) => cube(shifted(input, stage, by)),
        // 立方体を決めた座標で読む命令は、装置の側が拒む。
        (_, Place::Own) => flat([u, v]),
        (_, Place::Moved([du, dv])) => flat([u + du, v + dv]),
        (_, Place::At(at)) => flat(at),
        (_, Place::Toward([x, y, _])) => flat([f64::from(x), f64::from(y)]),
    }
}
