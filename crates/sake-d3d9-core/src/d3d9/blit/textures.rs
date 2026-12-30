//! テクスチャの画素の写し: IDirect3DDevice9::UpdateTexture と、MANAGED のテクスチャの装置の写し。
//!
//! 実機 (guest/d3d9tex.golden): UpdateTexture は書き換えた所だけを写し、写した先によらず記録を空にする。
//!
//! 実機 (guest/d3d9cube.golden): 書き換えた面の全ての段を写し、書き換えた所が無ければ、形の違うテクスチャの組でも何も写さず D3D_OK。
//!
//! 実機 (guest/d3d9pal.golden): MANAGED のテクスチャは、描くときに書き換えた所だけを装置の写しへ移す。
//!
//! 実機 (guest/d3d9volume.golden): 立体は下の段に縮めた直方体を写す。

use std::rc::Rc;

use sake_num::host_len;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Guests, Source, broken, copy_part, load_vec, store, total_bytes};
use crate::common::{D3D_OK, INVALIDCALL};
use crate::d3d9::calling::{Calling, device, refused};
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::image::{Image, POOL_DEFAULT, POOL_SYSTEMMEM};
use crate::d3d9::locking::spot::Spot;
use crate::d3d9::lookup::{texture, texture_mut};
use crate::d3d9::sizes::Array;
use crate::d3d9::surface::{Cuboid, Shape};
use crate::d3d9::texture::{Form, Place};

#[cfg(test)]
mod tests;

/// 段の形 `shape` の画素の先頭 `from` から `to` へ、直方体 `part` の塊の行を写す。
///
/// # 契約
/// - 前: `from` と `to` はこの形の段の画素の先頭 @caller
/// - 拒む: 読めないか書けない画素なら止まる
/// - 後: 直方体の画素は元の画素で、他は変わらない @test(tests::a_volume_box_is_copied)
fn copy_box(guest: &mut Guest<'_>, shape: Shape, part: Cuboid, (from, to): (Va, Va)) -> Result<(), Halt> {
    let outside = || broken("写す直方体の位置");
    let (rows, line) = shape.box_rows(part).ok_or_else(outside)?;
    for at in rows {
        let source = Array { base: from.get(), stride: 1 }.at(at).ok_or_else(outside)?;
        let target = Array { base: to.get(), stride: 1 }.at(at).ok_or_else(outside)?;
        let bytes = load_vec(guest, source, line)?;
        store(guest, target, &bytes)?;
    }
    Ok(())
}

/// 立体のテクスチャの組 `(from, to)` の書き換えた直方体を写す。段の形は `shapes`。
///
/// # 契約
/// - 前: 二つは段の形の同じ立体のテクスチャで、どの段も貸していない @caller
/// - 拒む: 画素が読めないか書けなければ止まる
/// - 後: 元の書き換えた直方体を下の段に縮めた所まで全ての段に写し、記録は空 @test(tests::a_volume_box_is_copied)
fn update_volume(state: Calling<'_>, (from, to): (u32, u32), shapes: &[Shape]) -> Result<(), Halt> {
    let Calling { objects, mut guest } = state;
    for part in texture_mut(objects, from)?.take_boxes() {
        for (shape, level) in shapes.iter().zip(0..) {
            let place = Place { face: 0, level: host_len(level) };
            let base = |owner| texture(objects, owner)?.image(place).and_then(Image::memory).ok_or_else(|| broken("立体の段の画素がゲストのメモリに無い"));
            let memory = (base(from)?, base(to)?);
            copy_box(&mut guest, *shape, part.lowered(level, *shape), memory)?;
        }
    }
    Ok(())
}

/// IDirect3DDevice9::UpdateTexture — SYSTEMMEM のテクスチャの書き換えた所を DEFAULT のテクスチャへ写す。
///
/// # 契約
/// - 拒む: 装置でない、テクスチャでない、読めない画素なら止まる。書き換えた所が在って、形か段の数か大きさか形式の違う組、段が幾つもあるときの一部だけの矩形、Lock か GetDC をしている組なら止まる
/// - 後: 元が SYSTEMMEM で先が DEFAULT なら、書き換えた面の全ての段の、書き換えた所の画素を写して記録を空にし D3D_OK。他の置き場所なら INVALIDCALL で何も変わらない @test(tests::only_the_soiled_part_is_updated)
/// - 失敗: 変えうる objects — 記録を空にし、幾つかの段を写した後で止まる
pub fn update_texture(state: Calling<'_>, (this, from, to): (ComObject, ComObject, ComObject)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    device(objects, this.0)?;
    let (source, target) = (texture(objects, from.0)?, texture(objects, to.0)?);
    let pools = [source, target].map(|texture| texture.image(Place::FIRST).map(|image| image.shape.pool));
    if pools != [Some(POOL_SYSTEMMEM), Some(POOL_DEFAULT)] {
        return Ok(Answer::new(INVALIDCALL));
    }
    let dirty = source.dirty();
    // 立体は直方体の記録を持つ ([`update_volume`])。
    if source.form != Form::Volume && dirty.is_empty() {
        return Ok(Answer::new(D3D_OK));
    }
    let shapes = source.shapes();
    // 使い道と置き場所の他は同じ形。
    let sizes = |shapes: &[Shape]| shapes.iter().map(|shape| Shape { usage: 0, pool: POOL_DEFAULT, ..*shape }).collect::<Vec<_>>();
    let volumes = source.form == Form::Volume && target.form == Form::Volume;
    let whole = shapes.first().map(|shape| shape.bounds());
    let parted = shapes.len() > 1 && dirty.iter().any(|(_, part)| Some(*part) != whole);
    if sizes(&shapes) != sizes(&target.shapes()) || (!volumes && (source.form != target.form || parted)) {
        return Err(refused(D3d9Case::UpdateShape));
    }
    if !source.images().into_iter().chain(target.images()).all(Image::idle) {
        return Err(refused(D3d9Case::CopyHeld));
    }
    if volumes {
        update_volume(Calling { objects, guest }, (from.0, to.0), &shapes)?;
        return Ok(Answer::new(D3D_OK));
    }
    for (face, part) in texture_mut(objects, from.0)?.take_dirty() {
        for (shape, level) in shapes.iter().zip(0..) {
            let place = Place { face, level };
            let base = Spot::Level(from.0, place).image(objects)?.memory().ok_or_else(|| broken("SYSTEMMEM のテクスチャの画素がゲストのメモリに無い"))?;
            let part = if level == 0 { part } else { shape.bounds() };
            copy_part(Calling { objects: &mut *objects, guest: guest.reborrow() }, Source { shape: *shape, base, part }, Spot::Level(to.0, place), [part.left, part.top])?;
        }
    }
    Ok(Answer::new(D3D_OK))
}

/// MANAGED のテクスチャ `this` の装置の写しを、書き換えた所だけゲストのメモリの画素に合わせる。
///
/// # 契約
/// - 拒む: テクスチャでないか、画素がゲストのメモリに無いか、読めない画素なら止まる
/// - 後: 写しは一番大きい段の画素で、書き換えた所の記録は空 @test(tests::the_shown_copy_follows_the_soiled_part)
/// - 失敗: 変えうる objects — 記録を空にし、写しの一部を読んだ後で止まる
pub fn refresh(state: Calling<'_>, this: u32) -> Result<(), Halt> {
    let Calling { objects, mut guest } = state;
    let texture = texture_mut(objects, this)?;
    let parts = texture.take_dirty();
    if parts.is_empty() {
        return Ok(());
    }
    let level = texture.image(Place::FIRST).ok_or_else(|| broken("段の無いテクスチャ"))?;
    let (shape, base) = (level.shape, level.memory().ok_or_else(|| broken("MANAGED のテクスチャの画素がゲストのメモリに無い"))?);
    // 溜めた描く命令が前の写しを持っていれば、その写しは残して新しい写しに書く。
    let shown = Rc::make_mut(&mut texture.shown);
    let Some(format) = shape.converted() else {
        shown.resize(host_len(total_bytes(shape)?), 0);
        for (_, part) in parts {
            Guests::of(Source { shape, base, part }, shape, [part.left, part.top])?.read(&mut guest, shown)?;
        }
        return Ok(());
    };
    // 写しは 32 ビットの色にしたもの。
    shown.resize(host_len(shape.shown_bytes().ok_or_else(|| broken("写しのバイト数"))?), 0);
    let mut raw = vec![0; host_len(total_bytes(shape)?)];
    for (_, part) in parts {
        Guests::of(Source { shape, base, part }, shape, [part.left, part.top])?.read(&mut guest, &mut raw)?;
        shape.unpack_part(format, &raw, part, shown).ok_or_else(|| broken("面の行の幅"))?;
    }
    Ok(())
}
