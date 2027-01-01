//! MANAGED のテクスチャの、描画が読む写し (D3D8.MANAGED.COPY)。
//!
//! 実機 (guest/d3d8managed.golden) は段ごとの写しを描画に読み、段 0 の書き換えた所を各段へ縮めて送る。小さい段だけの書き換えは、
//! 段 0 が変わるか写しを捨てるまで描画に出ない。

use sake_core::end::Broken;
use sake_num::host_len;
use sake_winapi::args::{ComObject, DataLength, Number};
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

use super::fixed::{Deviced, device};
use super::image::{Area, POOL_MANAGED};
use super::lock::Latching;
use super::lock::spot::{Spot, latch, mips};
use super::texture::{Mips, Subresource};
use super::query::{self, Shaped};
use super::resource::{self, Described, Resourcing};
use super::update::{Read, Written, copy_area, level_part};
use crate::common::table::Table;
use crate::common::{D3D_OK, Dirty};

#[cfg(test)]
mod tests;

const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// `texture` が MANAGED のテクスチャか。
fn is_managed<K: Latching>(objects: &mut Table<K>, texture: u32) -> bool {
    objects.get_mut(&texture).is_some_and(|object| object.kind.textured().is_some() && object.kind.level_shape(0).is_some_and(|shape| shape.pool == POOL_MANAGED))
}

/// 段の並び `mips` の段の数。
fn images(Mips { layout, levels }: Mips) -> usize {
    host_len(layout.faces().saturating_mul(levels))
}

/// `texture` の全ての段の写しを捨てる (次の描画はゲストの中身を丸ごと読む)。
///
/// # 契約
/// - 拒む: 段が引けなければ止まる
/// - 後: どの段も写しを持たない @test(tests::forgetting_drops_every_copy)
fn forget<K: Latching>(objects: &mut Table<K>, texture: u32) -> Result<(), Halt> {
    let images = images(mips(objects, texture)?);
    for index in 0..images {
        *latch(objects, Spot::Level { texture, index })?.0.seen = None;
    }
    Ok(())
}

/// `texture` の `index` 番目の段の写しへ、段 0 の書き換えた所 `parts` の分をゲストから送る。写しの無い段は何もしない。
fn send<K: Latching>(objects: &mut Table<K>, guest: &mut Guest<'_>, (texture, index, level): (u32, usize, u32), parts: &[Area]) -> Result<(), Halt> {
    let (found, ..) = latch(objects, Spot::Level { texture, index })?;
    let (shape, Some(base), Some(copy)) = (found.shape, found.base, found.seen.as_mut()) else { return Ok(()) };
    let mut now = vec![0; copy.len()];
    guest.read_into(base, &mut now).map_err(|_| broken("テクスチャの画素を読めない"))?;
    for part in parts {
        let part = level_part(*part, level, shape).ok_or_else(|| broken("書き換えた所の段の範囲"))?;
        copy_area(Read { pixels: &now, shape }, Written { pixels: copy, shape }, part).ok_or_else(|| broken("書き換えた所の写し"))?;
    }
    Ok(())
}

/// MANAGED のテクスチャ `texture` の写しを今の中身にする。段 0 の書き換えた所を各段へ送り、写しの無い段は丸ごと読む。
/// ほかのテクスチャは、写しの無い段を丸ごと読む。
///
/// # 契約
/// - 拒む: テクスチャでないか、読めない画素なら止まる
/// - 後: どの段も写しを持ち、MANAGED の書き換えた所は無い @test(tests::only_the_changed_part_of_a_copy_moves) @test(sake::guests d3d8managed::the_default_host_matches_windows)
/// - 失敗: 変えうる objects — 初めの方の段だけ写して止まる
pub(in crate::d3d8) fn see<K: Latching>(objects: &mut Table<K>, guest: &mut Guest<'_>, texture: u32) -> Result<(), Halt> {
    let mips = mips(objects, texture)?;
    if is_managed(objects, texture) {
        let marks = objects.get_mut(&texture).and_then(|object| object.kind.marks()).ok_or_else(|| broken("書き換えた所の無いテクスチャ"))?;
        let faces: Vec<Vec<Area>> = marks.iter_mut().map(Dirty::take).collect();
        for (face, parts) in (0..).zip(&faces).filter(|(_, parts)| !parts.is_empty()) {
            for level in 0..mips.levels {
                let index = mips.index(Subresource { face, level }).ok_or_else(|| broken("段の番号"))?;
                send(objects, guest, (texture, index, level), parts)?;
            }
        }
    }
    for index in 0..images(mips) {
        let (found, ..) = latch(objects, Spot::Level { texture, index })?;
        let Some(base) = found.base.filter(|_| found.seen.is_none()) else { continue };
        let len = found.shape.bytes().ok_or_else(|| broken("面のバイト数"))?;
        let mut read = vec![0; host_len(len)];
        guest.read_into(base, &mut read).map_err(|_| broken("テクスチャの画素を読めない"))?;
        *found.seen = Some(read);
    }
    Ok(())
}

/// IDirect3DResource8::PreLoad。MANAGED のテクスチャは写しを今の中身にする。
///
/// # 契約
/// - 拒む: 持ち主の無い物か、読めないテクスチャなら止まる
/// - 後: 0 @test(tests::preloading_sends_the_texture) @test(sake::guests d3d8managed::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn pre_load<K: Latching + Described>(state: Resourcing<'_, K>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let answer = resource::pre_load(Resourcing { objects, guest: guest.reborrow() }, (this,))?;
    if is_managed(objects, this.0) {
        see(objects, &mut guest, this.0)?;
    }
    Ok(answer)
}

/// IDirect3DBaseTexture8::SetLOD。番号が変わる MANAGED のテクスチャは写しを送り直す。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: [`query::set_lod`] の答え。番号が変われば写しを捨てた @test(tests::a_new_lod_drops_the_copies) @test(sake::guests d3d8managed::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn set_lod<K: Latching + Shaped>(state: Resourcing<'_, K>, (this, lod): (ComObject, Number)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let old = objects.get_mut(&this.0).and_then(|object| object.kind.textured()).map(|texture| *texture.lod);
    let answer = query::set_lod(Resourcing { objects, guest: guest.reborrow() }, (this, lod))?;
    let new = objects.get_mut(&this.0).and_then(|object| object.kind.textured()).map(|texture| *texture.lod);
    if old != new {
        forget(objects, this.0)?;
    }
    Ok(answer)
}

/// IDirect3DDevice8::ResourceManagerDiscardBytes。装置の MANAGED のテクスチャの写しを捨てる。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ止まる
/// - 後: D3D_OK @test(tests::discarding_drops_the_copies) @test(sake::guests d3d8managed::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn discard_bytes<K: Latching + Deviced>(state: Resourcing<'_, K>, (this, _bytes): (ComObject, DataLength)) -> Result<Answer, Halt> {
    let objects = state.objects;
    device(objects, this)?;
    forget_all(objects, this.0)?;
    Ok(Answer::new(D3D_OK))
}

/// 装置 `owner` の MANAGED のテクスチャの写しを全て捨てる。
///
/// # 契約
/// - 拒む: 段が引けなければ止まる
/// - 後: `owner` の MANAGED のテクスチャは写しを持たない @test(tests::discarding_drops_the_copies)
pub(in crate::d3d8) fn forget_all<K: Latching>(objects: &mut Table<K>, owner: u32) -> Result<(), Halt> {
    let mut owned = Vec::new();
    for (&id, object) in objects.iter() {
        if object.owner == Some(owner) {
            owned.push(id);
        }
    }
    for texture in owned {
        if is_managed(objects, texture) {
            forget(objects, texture)?;
        }
    }
    Ok(())
}
