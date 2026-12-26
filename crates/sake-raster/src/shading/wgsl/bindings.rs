//! `texture.wgsl` の読む二つのバッファの並べ方。
//!
//! `tables` は、n/255 の表 (256 語)、n/65535 の表 (65536 語)、線形の標本の割合の表 (32641 語)、資源の口ごとと取り方の口ごとの
//! 説明の位置 (0 は結び付けなし)、説明の順に並ぶ。

use super::super::output::byte;
use super::super::paint::Slab;
use super::super::texture::{Reach, Sampler, Texels, Texture};
use crate::drawing::mixed_share;
use crate::fixed3d::Block;
use sake_num::{Clamped as _, len64};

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
    made.extend((0..=u16::MAX).map(|part| (f32::from(part) / 65_535.0).to_bits()));
    made.extend((0..=MOST_MIXED).map(|part| mixed_share(part).to_bits()));
    made.resize(made.len().saturating_add(VIEWS).saturating_add(SAMPLERS), 0);
    made
}

/// 語の数の、WGSL の番号。
///
/// # 契約
/// - 後: 32 ビットに収まらなければ端 @test(cases_run_on_the_cpu)
///
/// 篩型で絞らない: 数はどの値でも (端で止まる)
fn number(count: usize) -> u32 {
    u32::clamped(len64(count))
}

/// テクセルの形の番号と、圧縮した塊の番号。
///
/// # 契約
/// - 後: `texture.wgsl` の `loaded` の分け方と同じ番号 @test(cases_run_on_the_cpu)
const fn format(texels: Texels) -> (u32, u32) {
    match texels {
        Texels::Rgba => (1, 0),
        Texels::Bgra => (2, 0),
        Texels::Packed(Block::Cut) => (3, 0),
        Texels::Packed(Block::Listed) => (3, 1),
        Texels::Packed(Block::Mixed) => (3, 2),
        Texels::Alpha => (4, 0),
        Texels::Word => (5, 0),
        Texels::Single => (6, 0),
    }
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
            let (format, kind) = format(texture.texels);
            let start = number(made.texels.len().saturating_mul(4));
            made.tables.extend([start, number(bytes.len()), format, kind, number(texture.levels.len())]);
            for &Slab { offset, row, width, height } in &texture.levels {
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
            let [across, down] = sampler.reach.map(reach);
            let [least, most] = sampler.range;
            let [single, ..] = sampler.border;
            made.tables.extend([smaller | larger << 1 | between << 2, across, down, sampler.bias.to_bits(), least.to_bits(), most.to_bits(), u32::from_le_bytes(sampler.border.map(byte)), single.to_bits()]);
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
