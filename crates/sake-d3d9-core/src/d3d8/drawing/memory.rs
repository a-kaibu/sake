//! 描画が読み書きする、頂点と番号とテクスチャと描く先。

use sake_core::end::Broken;
use sake_num::host_len;
use sake_raster::fixed3d::Level;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::{Drawn, refused, sight, va};
use crate::common::table::Table;
use crate::d3d8::cases::D3d8Case;
use crate::d3d8::draw::{Held, bound};
use crate::d3d8::image::Shape;
use crate::d3d8::lock::spot::{Spot, latch, spot};
use crate::d3d8::pixels::load;
use crate::d3d8::query::Textured;
use crate::d3d8::update::Layout;

/// 一度に読む長さ。長さはゲストが決めるので、読めた分だけ置き場を取る。
const STEP: usize = 1 << 16;

/// `len` バイトを `from` から読む。
///
/// # 契約
/// - 拒む: 読めなければ止まる
/// - 後: 読んだバイト @test(super::tests::a_long_read_keeps_the_bytes)
pub(super) fn read(guest: &mut Guest<'_>, from: u32, len: u32) -> Result<Vec<u8>, Halt> {
    let len = host_len(len);
    let mut bytes = Vec::new();
    let mut at = from;
    while bytes.len() < len {
        let start = bytes.len();
        let step = len.saturating_sub(start).min(STEP);
        bytes.resize(start.saturating_add(step), 0);
        let room = bytes.get_mut(start..).ok_or(Halt::Broken(Broken::State("読む置き場")))?;
        guest.read_into(va(at), room).map_err(|_| refused(D3d8Case::UnreadableArgs))?;
        at = at.wrapping_add(u32::try_from(step).or(Err(Halt::Broken(Broken::State("読む長さ"))))?);
    }
    Ok(bytes)
}

/// 面 `surface` の形。
pub(super) fn shape<K: Drawn>(objects: &mut Table<K>, surface: u32) -> Result<Shape, Halt> {
    let at = spot(objects, ComObject(surface))?;
    Ok(latch(objects, at)?.0.shape)
}

/// 描く先の面 `target` の画素を取り出す。ホストのメモリの面は空になる (描いた後に書き戻す)。
///
/// # 契約
/// - 拒む: 面でないか、読めなければ止まる
/// - 後: 画素と、書き戻す所 @test(super::tests::a_hosted_target_is_taken_out)
pub(super) fn lift<K: Drawn>(objects: &mut Table<K>, guest: &mut Guest<'_>, target: u32) -> Result<(Spot, Vec<u8>), Halt> {
    let at = spot(objects, ComObject(target))?;
    if let Some(pixels) = latch(objects, at)?.0.host {
        return Ok((at, core::mem::take(pixels)));
    }
    Ok((at, load(objects, guest, at)?))
}

/// 使う段ごとの、据えたテクスチャの番地と、並びと段の数と最も細かい段。
pub(super) struct Set {
    texture: u32,
    layout: Layout,
    images: usize,
    lod: u32,
}

/// 装置 `this` の使う段ごとの、据えたテクスチャの形。
///
/// # 契約
/// - 拒む: 装置でないか、据えた物がテクスチャでなければ止まる
/// - 後: 段の順の形 @test(sake::guests d3d8scene::the_default_host_matches_windows)
pub(super) fn shapes<K: Drawn>(objects: &mut Table<K>, this: u32) -> Result<Vec<Option<Set>>, Halt> {
    let used = bound(sight(objects, this)?.state);
    let mut stages = Vec::new();
    for texture in used {
        stages.push(if texture == 0 {
            None
        } else {
            let Textured { layout, levels, lod } = objects.get_mut(&texture).and_then(|object| object.kind.textured()).ok_or_else(|| refused(D3d8Case::NotDirect3dObject))?;
            let images = host_len(layout.faces()).checked_mul(host_len(levels)).ok_or(Halt::Broken(Broken::State("段の数")))?;
            Some(Set { texture, layout, images, lod: *lod })
        });
    }
    Ok(stages)
}

/// 装置 `this` の使う段のテクスチャの、ゲストのメモリの画素を写す。
///
/// # 契約
/// - 拒む: 装置でない、テクスチャでない、読めない画素なら止まる
/// - 後: 使う段のテクスチャのどの大きさも写しを持つ @test(super::tests::a_drawn_texture_is_copied)
/// - 失敗: 変えうる objects — 初めの方の段だけ写して止まる
pub(super) fn see_textures<K: Drawn>(objects: &mut Table<K>, guest: &mut Guest<'_>, this: u32) -> Result<(), Halt> {
    for Set { texture, images, .. } in shapes(objects, this)?.into_iter().flatten() {
        for index in 0..images {
            let (found, _) = latch(objects, Spot::Level { texture, index })?;
            let Some(base) = found.base.filter(|_| found.seen.is_none()) else { continue };
            let len = found.shape.bytes().ok_or(Halt::Broken(Broken::State("面のバイト数")))?;
            *found.seen = Some(read(guest, base.get(), len)?);
        }
    }
    Ok(())
}

/// 段の形 `shape` の画素 `texels` の、手前からの面。大きさが 16 ビットに収まらなければ `None`。
fn slices(shape: Shape, texels: &[u8]) -> Option<Vec<Level<'_>>> {
    let (pitch, _) = shape.rows()?;
    let (width, height) = (u16::try_from(shape.width).ok()?, u16::try_from(shape.height).ok()?);
    let slice = host_len(shape.slice_bytes()?);
    Some(texels.chunks_exact(slice.max(1)).map(|texels| Level { width, height, pitch: host_len(pitch), texels }).collect())
}

/// 形 `shapes` のテクスチャの、標本の元。
///
/// # 契約
/// - 拒む: 段の無いテクスチャなら止まる
/// - 後: 段の順のテクスチャ。画素の無い段は `None` @test(super::tests::a_drawn_texture_is_copied) @test(sake::guests d3d8mip::the_default_host_matches_windows) @test(sake::guests d3d8volume::the_default_host_matches_windows)
pub(super) fn held<'a, K: Drawn>(objects: &'a Table<K>, shapes: &[Option<Set>]) -> Result<Vec<Option<Held<'a>>>, Halt> {
    let mut stages = Vec::new();
    for set in shapes {
        stages.push(match set {
            None => None,
            Some(Set { texture, layout, images, lod }) => {
                let kind = &objects.get(texture).ok_or_else(|| refused(D3d8Case::NotDirect3dObject))?.kind;
                let first = kind.level_shape(0).ok_or(Halt::Broken(Broken::State("段の無いテクスチャ")))?;
                let levels = (0..*images).map(|index| slices(kind.level_shape(index)?, kind.texels(index)?)).collect();
                Some(Held { layout: *layout, format: first.format, lod: *lod, levels })
            }
        });
    }
    Ok(stages)
}
