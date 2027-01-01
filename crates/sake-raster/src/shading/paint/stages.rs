//! 頂点の段と画素の段を、呼び手の用意した値で動かす。三角形を塗る規則を持たない呼び手 (OpenGL) のためのもの。

use crate::shading::texture::Surfaces;
use super::*;
use super::vertices::Sheets;
use sake_geom::Size;

use crate::shading::contents::Contents;
use crate::shading::math;
use crate::shading::texture::{Octets, Texels};

/// 一組の頂点と画素のシェーダーと、二つが読む定数のバッファ。
#[derive(Clone, Copy, Debug)]
pub struct Linkage<'a> {
    /// 頂点の段。
    pub vertex: &'a Recipe,
    /// 画素の段。
    pub pixel: &'a Recipe,
    /// 定数のバッファの口ごとの、四つの要素の並び。
    pub constants: &'a [Vec<[u32; PARTS]>],
    /// 資源と取り方の口ごとのテクスチャ。同じ番号の口が一つの組。
    pub pictures: &'a [Picture],
}

/// 呼び手の持つ画素の、一つの段のテクスチャと取り方。
#[derive(Clone, Debug)]
pub struct Picture {
    texture: Texture,
    bytes: Rc<Vec<u8>>,
    sampler: Sampler,
}

impl Picture {
    /// 赤・緑・青・アルファの順の 8 ビットの画素 `rgba` の、幅と高さのテクスチャ。行は座標の小さい方から。
    ///
    /// # 契約
    /// - 後: 取り方 `sampler` で引くテクスチャ @test(stages_sample_the_pictures)
    #[must_use]
    pub fn new(rgba: Vec<u8>, size: Size<u16>, sampler: Sampler) -> Picture {
        Picture::chain(vec![(rgba, size)], sampler)
    }

    /// 段の並びのテクスチャ。`levels` は大きい段から。画素の並びは [`Picture::new`] と同じ。
    ///
    /// # 契約
    /// - 後: 取り方 `sampler` で引くテクスチャ @test(chains_are_sampled_by_their_levels)
    #[must_use]
    pub fn chain(levels: Vec<(Vec<u8>, Size<u16>)>, sampler: Sampler) -> Picture {
        let mut bytes = Vec::new();
        let slabs = levels
            .into_iter()
            .map(|(rgba, Size { width, height })| {
                let slab = Slab { offset: bytes.len(), row: usize::from(width).saturating_mul(4), width, height };
                bytes.extend(rgba);
                slab
            })
            .collect();
        let texture = Texture { memory: Contents::default(), texels: Texels::Octets(Octets::Rgba), surfaces: Surfaces::Layers(vec![slabs]), truncates: false, line: false };
        Picture { texture, bytes: Rc::new(bytes), sampler }
    }

    /// 座標 `at` の色。`steps` は右と下の隣の画素との座標の差で、段はこの長い方から決まる (画素の段の標本と同じ規則)。
    ///
    /// # 契約
    /// - 後: 差が無ければ初めの段を広げる取り方で引いた色 @test(chains_are_sampled_by_their_levels)
    #[must_use]
    pub fn sample(&self, at: [f32; 2], steps: [[f32; 2]; 2]) -> [f32; PARTS] {
        let Size { width, height } = self.texture.surfaces.first().map(|slab| Size { width: slab.width, height: slab.height }).absent(Absent::PastEnd, Size { width: 1, height: 1 });
        let square = |[u, v]: [f32; 2]| {
            let (across, down) = (u * f32::from(width), v * f32::from(height));
            across * across + down * down
        };
        let [right, below] = steps;
        self.texture.point(&self.bytes, &self.sampler, at, math::level(square(right).max(square(below))))
    }
}

/// 頂点の段の答え。
#[derive(Clone, Debug, PartialEq)]
pub struct Shaded {
    /// 同次の座標の位置。
    pub position: [f32; PARTS],
    /// 画素の段の読む値。読む順。
    pub varyings: Vec<f32>,
}

/// レジスタの要素 `part` の、並びの値を置く。
fn placed(registers: &mut [Register], register: usize, part: usize, lane: usize, word: u32) {
    if let Some(value) = registers.get_mut(register).and_then(|register| register.get_mut(part)).and_then(|lanes| lanes.get_mut(lane)) {
        *value = word;
    }
}

/// レジスタの要素 `part` の、並びの値。
fn taken(registers: &[Register], register: usize, part: usize, lane: usize) -> u32 {
    registers.get(register).and_then(|register| register.get(part)).and_then(|lanes| lanes.get(lane)).copied().absent(Absent::PastEnd, 0)
}

impl<'a> Linkage<'a> {
    /// 段の標本する先。
    fn sheets(&self) -> Sheets<'a> {
        Sheets {
            textures: self.pictures.iter().map(|picture| Some((&picture.texture, Rc::clone(&picture.bytes)))).collect(),
            samplers: self.pictures.iter().map(|picture| Some(&picture.sampler)).collect(),
        }
    }

    /// 頂点を頂点の段に通す。`inputs` は頂点ごとの、入力のレジスタの順の値。
    ///
    /// # 契約
    /// - 後: 頂点と同じ順の、位置と画素の段の読む値。渡していないレジスタは 0 @test(stages_carry_values_from_vertex_to_pixel)
    #[must_use]
    pub fn vertices(&self, inputs: &[Vec<[f32; PARTS]>]) -> Vec<Shaded> {
        let mut machine = Machine::new(self.vertex, self.constants);
        let place = self.vertex.position.absent(Absent::Omitted, usize::MAX);
        let sheets = self.sheets();
        let mut made = Vec::with_capacity(inputs.len());
        for batch in inputs.chunks(LANES) {
            for (lane, values) in batch.iter().enumerate() {
                for (register, value) in values.iter().enumerate() {
                    for (part, value) in value.iter().enumerate() {
                        placed(&mut machine.inputs, register, part, lane, value.to_bits());
                    }
                }
            }
            machine.run(&sheets);
            let word = |register: usize, part: usize, lane: usize| f32::from_bits(taken(&machine.outputs, register, part, lane));
            made.extend((0..batch.len()).map(|lane| Shaded {
                position: [0, 1, 2, 3].map(|part| word(place, part, lane)),
                varyings: self.pixel.reads.iter().map(|(register, part)| word(*register, *part, lane)).collect(),
            }));
        }
        made
    }

    /// [`Shaded::varyings`] の位置のうち、画素の段の入力のレジスタ `register` のものと、その要素。
    ///
    /// # 契約
    /// - 後: 位置は値の数より小さく、そのレジスタのもの全て @test(read_places_name_one_register)
    #[must_use]
    pub fn read_from(&self, register: usize) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        for (at, (held, part)) in self.pixel.reads.iter().enumerate() {
            if *held == register {
                found.push((at, *part));
            }
        }
        found
    }

    /// 画素を画素の段に通す。`values` は画素ごとの、[`Shaded::varyings`] の順の値。
    ///
    /// # 契約
    /// - 後: 画素と同じ順の、一つ目の描く先の色。捨てた画素は `None` @test(stages_carry_values_from_vertex_to_pixel)
    #[must_use]
    pub fn pixels(&self, values: &[Vec<f32>]) -> Vec<Option<[f32; PARTS]>> {
        let mut machine = Machine::new(self.pixel, self.constants);
        let sheets = self.sheets();
        let mut made = Vec::with_capacity(values.len());
        for batch in values.chunks(LANES) {
            for (lane, values) in batch.iter().enumerate() {
                for ((register, part), value) in self.pixel.reads.iter().zip(values) {
                    placed(&mut machine.inputs, *register, *part, lane, value.to_bits());
                }
            }
            machine.run(&sheets);
            made.extend((0..batch.len()).map(|lane| {
                let color = [0, 1, 2, 3].map(|part| f32::from_bits(taken(&machine.outputs, 0, part, lane)));
                machine.kept.get(lane).is_some_and(|kept| *kept != 0).then_some(color)
            }));
        }
        made
    }

    /// 2×2 の画素の組を画素の段に通す。組は左上・右上・左下・右下の順で、画面の差 (`ddx`・`ddy`) は組の中で取る。
    ///
    /// # 契約
    /// - 後: 組と画素の順の色。捨てた画素は `None` @test(stages_carry_values_from_vertex_to_pixel)
    #[must_use]
    pub fn quads(&self, quads: &[[Vec<f32>; 4]]) -> Vec<[Option<[f32; PARTS]>; 4]> {
        // 並びは上の行の [`ACROSS`] 個、下の行の [`ACROSS`] 個。足りない組は繰り返して埋める。
        let mut made = Vec::with_capacity(quads.len());
        for some in quads.chunks(ACROSS / 2) {
            let mut row = Vec::with_capacity(ACROSS * 2);
            for first in [0, 2] {
                for quad in some.iter().cycle().take(ACROSS / 2) {
                    let [a, b, c, d] = quad;
                    let pair = if first == 0 { [a, b] } else { [c, d] };
                    row.extend(pair.map(Clone::clone));
                }
            }
            let shaded = self.pixels(&row);
            // 二画素ずつの組の、前の半分が上の行。
            let pairs = shaded.as_chunks::<2>().0;
            for (&[a, b], &[c, d]) in pairs.iter().zip(pairs.iter().skip(ACROSS / 2)).take(some.len()) {
                made.push([a, b, c, d]);
            }
        }
        made
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_geom::Size;

    use super::{Linkage, Picture};
    use crate::shading::run::{Level, Sampling as _};
    use crate::shading::texture::{Reach, Reduction, Sampler};

    proptest! {
        #[test]
        fn stages_sample_the_pictures(rows in proptest::collection::vec(any::<u8>(), 24), column in 0u16..3, row in 0u16..2) {
            let sampler = Sampler { reduction: Reduction::Weighted, blends: [false; 3], reach: [Reach::Clamp; 3], bias: 0.0, range: [0.0; 2], border: [0.0; 4], anisotropy: 1 };
            let pictures = [Picture::new(rows.clone(), Size { width: 3, height: 2 }, sampler)];
            let empty = crate::shading::tests::passes();
            let linkage = Linkage { vertex: &empty, pixel: &empty, constants: &[], pictures: &pictures };
            let middle = |at: u16, count: f32| ((f32::from(at) + 0.5) / count).to_bits();
            let at = [[middle(column, 3.0); 16], [middle(row, 2.0); 16], [0; 16], [0; 16]];
            let sampled = linkage.sheets().sample(0, 0, &at, Level::Given(&[0; 16]), None, [0; 3]);
            let start = usize::from(row.saturating_mul(3).saturating_add(column)).saturating_mul(4);
            let wanted = rows.iter().skip(start).take(4).map(|&part| (f32::from(part) / 255.0).to_bits());
            prop_assert!(sampled.iter().map(|lanes| lanes[0]).eq(wanted));
        }

        #[test]
        fn read_places_name_one_register(reads in proptest::collection::vec((0usize..4, 0usize..4), 0..12), register in 0usize..4) {
            let empty = crate::shading::tests::passes();
            let mut pixel = crate::shading::tests::passes();
            pixel.reads = reads.clone();
            let linkage = Linkage { vertex: &empty, pixel: &pixel, constants: &[], pictures: &[] };
            let found = linkage.read_from(register);
            prop_assert_eq!(found.len(), reads.iter().filter(|(held, _)| *held == register).count());
            prop_assert!(found.iter().all(|&(at, part)| reads.get(at) == Some(&(register, part))));
        }
    }
}
