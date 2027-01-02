//! 乱数のテクスチャと取り方。

use super::*;
use crate::shading::run::Lane;
use crate::shading::texture::{Reduction, Surfaces};

/// 一つのテクスチャを一つの取り方で標本する。
#[derive(Debug)]
pub(super) struct Sheets {
    pub(super) texture: Texture,
    pub(super) bytes: Vec<u8>,
    pub(super) sampler: Sampler,
}

impl Sampling for Sheets {
    fn sample(&self, _view: usize, _sampler: usize, at: &Register, level: Level<'_>, reference: Option<&Lane>, moved: [i32; 3]) -> Register {
        self.texture.sample(&self.bytes, &self.sampler, at, level, reference, moved)
    }

    fn gather(&self, _view: usize, _sampler: usize, at: &Register, pick: &crate::shading::run::Pick) -> Register {
        self.texture.gather(&self.bytes, &self.sampler, at, pick)
    }

    fn extent(&self, _view: usize, level: u32) -> crate::shading::sizes::Extent {
        self.texture.surfaces.extent(level)
    }

    fn texel(&self, _view: usize, at: &Register) -> Register {
        self.texture.texels_at(&self.bytes, at)
    }
}

pub(super) fn sheets() -> impl Strategy<Value = Sheets> {
    let texels = proptest::sample::select(vec![
        Texels::Octets(Octets::Rgba), Texels::Octets(Octets::Bgra), Texels::Octets(Octets::Bgrx), Texels::Octets(Octets::Alpha), Texels::Octets(Octets::Red), Texels::Octets(Octets::Pair),
        Texels::Wide(Wide::SrgbRgba), Texels::Wide(Wide::SrgbBgra), Texels::Wide(Wide::Ten), Texels::Wide(Wide::Eleven), Texels::Wide(Wide::Word1), Texels::Wide(Wide::Word2), Texels::Wide(Wide::Word4),
        Texels::Wide(Wide::Half1), Texels::Wide(Wide::Half2), Texels::Wide(Wide::Half4), Texels::Wide(Wide::Single1), Texels::Wide(Wide::Single2), Texels::Wide(Wide::Single4),
        Texels::Packed(Block::Cut), Texels::Packed(Block::Listed), Texels::Packed(Block::Mixed),
    ]);
    let size = (1u16..7, 1u16..7, 1usize..4, 1usize..4);
    let blends = proptest::array::uniform3(any::<bool>());
    let reaches = proptest::array::uniform3(proptest::sample::select(vec![Reach::Wrap, Reach::Mirror, Reach::Clamp, Reach::Border, Reach::Once]));
    let range = (-2.0f32..3.0, -1.0f32..6.0);
    let border = proptest::array::uniform4(-0.5f32..1.5);
    (texels, size, blends, reaches, (-2.0f32..2.0, range), border, proptest::collection::vec(any::<u8>(), 4096), any::<[bool; 3]>()).prop_map(
        |(texels, (width, height, count, stack), blends, reach, (bias, (least, most)), border, noise, [truncates, deep, cube])| {
            // 立方体は 8 ビットの形の正方形の 6 面。
            let cube = match texels {
                Texels::Octets(kind) if cube => Some(kind),
                Texels::Octets(_) | Texels::Packed(_) | Texels::Wide(_) | Texels::Whole(_) => None,
            };
            let height = if cube.is_some() { width } else { height };
            // 塊に縮めた形は、奥行きを持たせない。
            let deep = deep && !matches!(texels, Texels::Packed(_));
            let mut offset = 0usize;
            let mut slab = |level: usize| {
                let (width, height) = ((width >> level).max(1), (height >> level).max(1));
                let (row, rows) = match texels {
                    Texels::Octets(Octets::Rgba | Octets::Bgra | Octets::Bgrx) => (usize::from(width).saturating_mul(4), usize::from(height)),
                    Texels::Octets(Octets::Pair) => (usize::from(width).saturating_mul(2), usize::from(height)),
                    Texels::Octets(Octets::Alpha | Octets::Red) => (usize::from(width), usize::from(height)),
                    Texels::Wide(kind) => (usize::from(width).saturating_mul(kind.size()), usize::from(height)),
                    Texels::Whole(element) => (usize::from(width).saturating_mul(sake_num::host_len(element.size())), usize::from(height)),
                    Texels::Packed(kind) => (usize::from(width.div_ceil(4)).saturating_mul(kind.size()), usize::from(height.div_ceil(4))),
                };
                let made = Slab { offset, row, width, height };
                offset = offset.saturating_add(row.saturating_mul(rows));
                made
            };
            let surfaces = if let Some(kind) = cube {
                Surfaces::Cube(kind, [(); 6].map(|()| (0..count).map(&mut slab).collect()))
            } else if deep {
                Surfaces::Volume((0..count).map(|level| (0..(stack >> level).max(1)).map(|_| slab(level)).collect()).collect())
            } else {
                Surfaces::Layers((0..stack).map(|_| (0..count).map(&mut slab).collect()).collect())
            };
            let bytes = noise.iter().copied().take(offset).collect();
            let texture = Texture { memory: Contents::of(Vec::new()), texels, surfaces, truncates, line: false };
            Sheets { texture, bytes, sampler: Sampler { reduction: Reduction::Weighted, blends, reach, bias, range: [least, most], border, anisotropy: 1 } }
        },
    )
}
