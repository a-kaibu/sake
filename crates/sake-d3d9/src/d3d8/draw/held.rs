//! 据えたテクスチャの画素を、描画の読む形にする。

use super::super::D3d8;
use super::super::image::{Image, Place};
use sake::end::End;
use sake::guest::host_len;
use sake::win::state;
use sake_d3d9_core::d3d8::draw::{Held, bound};
use sake_raster::fixed3d::Level;

/// 段の中身 `image` の、標本の元。
///
/// # 契約
/// - 拒む: 画素が無いか、大きさが 16 ビットに収まらなければ `None`
/// - 後: 大きさと画素の、手前からの面 @test(sake::guests d3d8mip::the_default_host_matches_windows) @test(sake::guests d3d8volume::the_default_host_matches_windows)
fn level(image: &Image) -> Option<Vec<Level<'_>>> {
    let Image { shape, place, seen, .. } = image;
    let texels = match (place, seen) {
        (Place::Host(pixels), _) | (Place::Guest(_), Some(pixels)) => pixels.as_slice(),
        (Place::Guest(_), None) | (Place::Depth(_), _) => return None,
    };
    let (pitch, _) = shape.rows()?;
    let (width, height) = (u16::try_from(shape.width).ok()?, u16::try_from(shape.height).ok()?);
    let slice = host_len(shape.slice_bytes()?);
    let slices = texels.chunks_exact(slice.max(1)).map(|texels| Level { width, height, pitch: host_len(pitch), texels });
    Some(slices.collect())
}

/// 装置 `this` の使う段ごとの、据えたテクスチャ。
///
/// # 契約
/// - 拒む: 装置でないか、据えた物がテクスチャでなければ `api` の `End`
/// - 後: 段の順のテクスチャ @test(sake::guests d3d8scene::the_default_host_matches_windows)
pub(super) fn held<'a>(d3d: &'a D3d8, api: &'static str, this: u32) -> Result<Vec<Option<Held<'a>>>, End> {
    let mut stages = Vec::new();
    for texture in bound(&d3d.device(api, this)?.state) {
        stages.push(if texture == 0 {
            None
        } else {
            let texture = d3d.texture(api, texture)?;
            let first = texture.first().ok_or(state("段の無いテクスチャ"))?;
            Some(Held { layout: texture.layout, format: first.format, lod: texture.lod, levels: texture.images.iter().map(level).collect() })
        });
    }
    Ok(stages)
}
