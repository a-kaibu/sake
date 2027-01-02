//! `texture.wgsl` の読む二つのバッファの並べ方。
//!
//! `tables` は、n/255 の表 (256 語)、n/65535 の表 (65536 語)、線形の標本の割合の表 (32641 語)、資源の口ごとと取り方の口ごとの
//! 説明の位置 (0 は結び付けなし)、説明の順に並ぶ。

use super::super::output::byte;
use super::super::paint::Slab;
use super::super::texture::{Reach, Sampler, Sheet, Surfaces, Texels, Texture};
use crate::drawing::mixed_share;
use crate::fixed3d::Block;
use sake_num::{Clamped as _, OrAbsent as _, len64};

/// 資源の口の数 (D3D11_COMMONSHADER_INPUT_RESOURCE_SLOT_COUNT)。
const VIEWS: usize = 128;
/// 取り方の口の数 (D3D11_COMMONSHADER_SAMPLER_SLOT_COUNT)。
const SAMPLERS: usize = 16;
/// 混ぜた後の 128 倍の値の上限 (255 * 128)。
const MOST_MIXED: u16 = 32_640;

/// `texture.wgsl` の `texels` と `tables`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bindings {
    /// テクスチャの中身を続けたもの (四バイトで一語)。
    pub texels: Vec<u32>,
    /// 表と説明。
    pub tables: Vec<u32>,
}

/// 資源の口に結び付けた、テクスチャと今の中身。
#[derive(Clone, Copy, Debug)]
pub struct Viewed<'a> {
    /// 資源の口の番号。
    pub slot: u32,
    /// テクスチャの形。
    pub texture: &'a Texture,
    /// 今の中身。
    pub bytes: &'a [u8],
}

/// 割合の表と、空の口の位置。
///
/// # 契約
/// - 後: CPU の標本の割り算と同じ値 @test(cases_run_on_the_cpu)
fn tables() -> Vec<u32> {
    let mut made: Vec<u32> = (0..=u8::MAX).map(|part| (f32::from(part) / 255.0).to_bits()).collect();
    made.extend((0..=MOST_MIXED).map(|part| mixed_share(part).to_bits()));
    made.resize(made.len().saturating_add(VIEWS).saturating_add(SAMPLERS), 0);
    made
}

/// 語の数の、WGSL の番号。
///
/// # 契約
/// - 後: 32 ビットに収まらなければ端 @test(cases_run_on_the_cpu)
fn number(count: usize) -> u32 {
    u32::clamped(len64(count))
}

/// 形の語の下 4 ビット: 8 ビットずつの四つの要素。
const EIGHTS: u32 = 1;
/// 圧縮した塊。
const BLOCKS: u32 = 2;
/// 単精度の四つの要素。
const SINGLES: u32 = 3;

/// 持つ要素のビットを置く位置。
const PRESENT: u32 = 4;
/// 要素の少ない 8 ビットの形のしるし。
const NARROW: u32 = 1 << 8;

/// 線形の標本の端数を切り捨てるしるし。
const TRUNCATES: u32 = 1 << 9;

/// 3D テクスチャのしるし。
const VOLUME: u32 = 1 << 10;
/// 立方体テクスチャのしるし。
const CUBE: u32 = 1 << 11;

/// テクセルの形の語と、圧縮した塊の番号。
///
/// # 契約
/// - 後: `texture.wgsl` の `loaded` の分け方と同じ語 @test(cases_run_on_the_cpu)
fn format(texels: Texels) -> (u32, u32) {
    let present = texels.present().into_iter().rev().fold(0, |made, present| made << 1 | u32::from(present)) << PRESENT;
    let (code, kind) = match texels {
        Texels::Octets(octets) => (if octets.narrow() { EIGHTS | NARROW } else { EIGHTS }, 0),
        Texels::Packed(Block::Cut) => (BLOCKS, 0),
        Texels::Packed(Block::Listed) => (BLOCKS, 1),
        Texels::Packed(Block::Mixed) => (BLOCKS, 2),
        Texels::Wide(_) | Texels::Whole(_) => (SINGLES, 0),
    };
    (code | present, kind)
}

/// WGSL が読む中身と、枚の順・段の順に並べた面。圧縮した塊はそのまま、他はテクセルを一つずつ、8 ビットの形は赤・緑・青・アルファの 8 ビット、
/// 広い形は単精度の四つに並べ直す。
///
/// # 契約
/// - 後: `texture.wgsl` が CPU の標本と同じ値を読む並び @test(cases_run_on_the_cpu)
fn laid(texture: &Texture, bytes: &[u8]) -> (Vec<u8>, Vec<Slab>) {
    let surfaces = match &texture.surfaces {
        Surfaces::Layers(groups) | Surfaces::Volume(groups) => groups.iter().flatten().copied().collect(),
        Surfaces::Cube(_, faces) => faces.iter().flatten().copied().collect::<Vec<_>>(),
    };
    let size = match texture.texels {
        Texels::Packed(_) => return (bytes.to_vec(), surfaces),
        Texels::Octets(_) => 4,
        Texels::Wide(_) | Texels::Whole(_) => 16,
    };
    let (mut made, mut levels) = (Vec::new(), Vec::new());
    for surface in surfaces {
        let sheet = Sheet { bytes, surface };
        levels.push(Slab { offset: made.len(), row: usize::from(surface.width).saturating_mul(size), ..surface });
        for row in 0..u32::from(surface.height) {
            for column in 0..u32::from(surface.width) {
                match texture.texels {
                    Texels::Wide(kind) => made.extend(sheet.wide(kind, column, row).into_iter().flat_map(|part| part.to_bits().to_le_bytes())),
                    Texels::Octets(kind) => made.extend(sheet.octets(kind, column, row)),
                    Texels::Whole(element) => made.extend(sheet.whole(element, column, row).into_iter().flat_map(u32::to_le_bytes)),
                    Texels::Packed(_) => {}
                }
            }
        }
    }
    (made, levels)
}

/// 外の座標の扱いの番号。
///
/// # 契約
/// - 後: D3D11_TEXTURE_ADDRESS_MODE の値 @test(cases_run_on_the_cpu)
const fn reach(reach: Reach) -> u32 {
    match reach {
        Reach::Wrap => 1,
        Reach::Mirror => 2,
        Reach::Clamp => 3,
        Reach::Border => 4,
        Reach::Once => 5,
    }
}

impl Bindings {
    /// 資源 `views` と取り方 `samplers` を並べる。同じ口は後のものが勝つ。口の数を超える番号は結び付けない。
    ///
    /// # 契約
    /// - 後: `texture.wgsl` の `sample` が `Texture::sample` と同じ値を読める並び @test(cases_run_on_the_cpu)
    #[must_use]
    pub fn new(views: &[Viewed<'_>], samplers: &[(u32, Sampler)]) -> Self {
        let mut made = Bindings { texels: Vec::new(), tables: tables() };
        let places = made.tables.len().saturating_sub(VIEWS.saturating_add(SAMPLERS));
        for viewed in views {
            let Viewed { slot, texture, bytes } = *viewed;
            let Some(place) = usize::try_from(slot).ok().filter(|slot| *slot < VIEWS).map(|slot| places.saturating_add(slot)) else { continue };
            let at = number(made.tables.len());
            let (mut format, kind) = format(texture.texels);
            if texture.truncates {
                format |= TRUNCATES;
            }
            let (bytes, mut levels) = laid(texture, bytes);
            let start = number(made.texels.len().saturating_mul(4));
            let count = texture.surfaces.count();
            // 2D は枚の数と枚・段の順の面。3D は一番大きい段の奥行きと、段ごとの初めの面 (後の面は同じ幅で続けて並ぶ)。
            let layers = match &texture.surfaces {
                Surfaces::Layers(layers) => layers.len(),
                Surfaces::Volume(of) => of.first().map(Vec::len).absent(sake_num::Absent::PastEnd, 0),
                Surfaces::Cube(..) => 1,
            };
            if matches!(texture.surfaces, Surfaces::Cube(..)) {
                format |= CUBE;
            }
            if let Surfaces::Volume(of) = &texture.surfaces {
                let mut next = 0;
                levels = of.iter().filter_map(|slices| {
                    let first = levels.get(next).copied();
                    next = next.saturating_add(slices.len());
                    first
                }).collect();
                format |= VOLUME;
            }
            made.tables.extend([start, number(bytes.len()), format, kind, number(count), number(layers)]);
            for Slab { offset, row, width, height } in levels {
                made.tables.extend([number(offset), number(row), u32::from(width), u32::from(height)]);
            }
            made.texels.extend(bytes.chunks(4).map(|chunk| {
                let mut word = [0; 4];
                for (word, byte) in word.iter_mut().zip(chunk) {
                    *word = *byte;
                }
                u32::from_le_bytes(word)
            }));
            if let Some(place) = made.tables.get_mut(place) {
                *place = at;
            }
        }
        for &(slot, sampler) in samplers {
            let Some(place) = usize::try_from(slot).ok().filter(|slot| *slot < SAMPLERS).map(|slot| places.saturating_add(VIEWS).saturating_add(slot)) else { continue };
            let at = number(made.tables.len());
            let [smaller, larger, between] = sampler.blends.map(u32::from);
            let [across, down, deep] = sampler.reach.map(reach);
            let [least, most] = sampler.range;
            made.tables.extend([smaller | larger << 1 | between << 2, across, down, sampler.bias.to_bits(), least.to_bits(), most.to_bits()]);
            made.tables.extend(sampler.border.map(f32::to_bits));
            made.tables.push(u32::from_le_bytes(sampler.border.map(byte)));
            made.tables.push(deep);
            if let Some(place) = made.tables.get_mut(place) {
                *place = at;
            }
        }
        // 空の切れ端はバッファにできない。
        if made.texels.is_empty() {
            made.texels.push(0);
        }
        made
    }
}
