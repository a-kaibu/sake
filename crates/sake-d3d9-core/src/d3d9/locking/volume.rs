//! 立体のテクスチャの箱の Lock と、書き換えた直方体。
//!
//! 実機 (guest/d3d9volume.golden): Lock は D3DLOCKED_BOX (行の幅、一枚のバイト数、左上手前の画素の番地) を書く。動的でない DEFAULT の
//! 段は三つの 0 を書いて D3DERR_INVALIDCALL。Lock していない段の UnlockBox も D3DERR_INVALIDCALL。書き換えた所は一番大きい段の直方体を
//! 面の矩形と同じ数え方で覚える。

use sake_core::end::Broken;
use sake_num::host_len;
use sake_winapi::args::{ComObject, Flags, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{keeps_clean, known_lock};
use crate::common::table::Table;
use crate::common::{D3D_OK, INVALIDCALL};
use crate::d3d9::calling::{Calling, kind, raise_words, read_words, refused};
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::image::{POOL_DEFAULT, USAGE_DYNAMIC};
use crate::d3d9::lookup::{texture, texture_mut};
use crate::d3d9::object::{Kind, Private, VolumeLevel};
use crate::d3d9::sizes::Array;
use crate::d3d9::surface::Cuboid;
use crate::d3d9::texture::Place;

#[cfg(test)]
mod tests;

/// 立体の段のオブジェクト `this` の指す段。
///
/// # 契約
/// - 拒む: IDirect3DVolume9 でなければ止まる
/// - 後: テクスチャと段の番号 @test(tests::a_volume_object_points_at_its_level)
fn volume_of(objects: &Table<Kind, Private>, this: u32) -> Result<VolumeLevel, Halt> {
    let Kind::Volume(volume) = kind(objects, this)? else {
        return Err(refused(D3d9Case::NotTexture));
    };
    Ok(*volume)
}

const fn place(level: usize) -> Place {
    Place { face: 0, level }
}

/// テクスチャ `owner` の段 `level` を Lock し、D3DLOCKED_BOX を `out` に書く。
///
/// # 契約
/// - 拒む: テクスチャでないか、測っていない旗か、読めない直方体なら止まる
/// - 後: 段が無いか Lock していれば INVALIDCALL で何も書かない。動的でない DEFAULT の段か、段の外か塊の境でない直方体なら三つの 0 を書いて INVALIDCALL。他は行の幅・一枚のバイト数・直方体の角の番地を書き、段は Lock され、一番大きい段なら READONLY も NO_DIRTY_UPDATE も無ければ直方体が汚れる @test(tests::a_box_lock_hands_out_the_corner)
/// - 順序: `out` に書いてから Lock した印を付ける
fn lock_box(state: Calling<'_>, owner: u32, level: usize, (out, part, flags): (Va, Va, u32)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let Some(image) = texture(objects, owner)?.image(place(level)) else {
        return Ok(Answer::new(INVALIDCALL));
    };
    if !image.idle() {
        return Ok(Answer::new(INVALIDCALL));
    }
    let (shape, base) = (image.shape, image.memory().ok_or(Halt::Broken(Broken::State("立体の段の画素がゲストのメモリに無い")))?);
    let refuse = |guest: &mut sake_winapi::guest::Guest<'_>| raise_words(guest, out, &[0, 0, 0]).map(|()| Answer::new(INVALIDCALL));
    if shape.pool == POOL_DEFAULT && shape.usage & USAGE_DYNAMIC == 0 {
        return refuse(&mut guest);
    }
    known_lock(flags)?;
    let chosen = if part.get() == 0 {
        shape.whole()
    } else {
        let Some(chosen) = Cuboid::of(read_words(&mut guest, part)?, shape) else {
            return refuse(&mut guest);
        };
        chosen
    };
    let pitch = shape.row_bytes().ok_or(Halt::Broken(Broken::State("面の行の幅")))?;
    let slice = shape.slice_bytes().ok_or(Halt::Broken(Broken::State("立体の一枚のバイト数")))?;
    let corner = shape.offset(chosen.area, pitch).and_then(|rows| Array { base: rows, stride: slice }.at(chosen.front));
    let bits = corner.and_then(|corner| Array { base: base.get(), stride: 1 }.at(corner)).ok_or(Halt::Broken(Broken::State("Lock の角の番地")))?;
    raise_words(&mut guest, out, &[pitch, slice, bits])?;
    let kept = texture_mut(objects, owner)?;
    kept.image_mut(place(level)).ok_or(Halt::Broken(Broken::State("Lock する立体の段が無い")))?.hold_locked();
    if level == 0 && !keeps_clean(flags) {
        kept.soil_box(chosen).ok_or(Halt::Broken(Broken::State("段の無いテクスチャ")))?;
    }
    Ok(Answer::new(D3D_OK))
}

/// テクスチャ `owner` の段 `level` の Lock を解く。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: 段が Lock していれば解いて D3D_OK、他は INVALIDCALL で何も変わらない @test(tests::a_box_lock_hands_out_the_corner)
fn unlock_box(objects: &mut Table<Kind, Private>, owner: u32, level: usize) -> Result<Answer, Halt> {
    let released = texture_mut(objects, owner)?.image_mut(place(level)).is_some_and(crate::d3d9::image::Image::release_lock);
    Ok(Answer::new(if released { D3D_OK } else { INVALIDCALL }))
}

/// IDirect3DVolumeTexture9::LockBox。
///
/// # 契約
/// - 拒む: [`lock_box`] の拒むものなら止まる
/// - 後: 段 `level` の [`lock_box`] @test(tests::a_box_lock_hands_out_the_corner)
pub fn lock_texture_box(state: Calling<'_>, (this, level, out, part, flags): (ComObject, Index, Va, Va, Flags)) -> Result<Answer, Halt> {
    lock_box(state, this.0, host_len(level.0), (out, part, flags.0))
}

/// IDirect3DVolumeTexture9::UnlockBox。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: 段 `level` の [`unlock_box`] @test(tests::a_box_lock_hands_out_the_corner)
pub fn unlock_texture_box(state: Calling<'_>, (this, level): (ComObject, Index)) -> Result<Answer, Halt> {
    unlock_box(state.objects, this.0, host_len(level.0))
}

/// IDirect3DVolume9::LockBox。
///
/// # 契約
/// - 拒む: 立体の段でないか、[`lock_box`] の拒むものなら止まる
/// - 後: 指す段の [`lock_box`] @test(tests::a_volume_object_points_at_its_level)
pub fn lock_volume(state: Calling<'_>, (this, out, part, flags): (ComObject, Va, Va, Flags)) -> Result<Answer, Halt> {
    let volume = volume_of(state.objects, this.0)?;
    lock_box(state, volume.texture, volume.level, (out, part, flags.0))
}

/// IDirect3DVolume9::UnlockBox。
///
/// # 契約
/// - 拒む: 立体の段でなければ止まる
/// - 後: 指す段の [`unlock_box`] @test(tests::a_volume_object_points_at_its_level)
pub fn unlock_volume(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let volume = volume_of(state.objects, this.0)?;
    unlock_box(state.objects, volume.texture, volume.level)
}

/// IDirect3DVolume9::GetDesc。
///
/// # 契約
/// - 拒む: 立体の段でなければ止まる
/// - 後: 段の D3DVOLUME_DESC を書いて D3D_OK。書けない出力先ならアクセス違反の例外 @test(tests::a_volume_object_points_at_its_level)
pub fn get_volume_desc(state: Calling<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let volume = volume_of(objects, this.0)?;
    let image = texture(objects, volume.texture)?.image(place(volume.level));
    let desc = image.ok_or(Halt::Broken(Broken::State("指す立体の段が無い")))?.shape.volume_desc();
    raise_words(&mut guest, out, &desc)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DVolumeTexture9::AddDirtyBox。
///
/// # 契約
/// - 拒む: テクスチャでないか、読めない直方体なら止まる
/// - 後: NULL なら全体、段に収まる直方体ならそれが書き換えた所に加わって D3D_OK、他は INVALIDCALL で何も変わらない @test(tests::a_dirty_box_stays_inside_the_level)
pub fn add_dirty_box(state: Calling<'_>, (this, part): (ComObject, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let shape = texture(objects, this.0)?.image(Place::FIRST).ok_or(Halt::Broken(Broken::State("段の無いテクスチャ")))?.shape;
    let chosen = if part.get() == 0 {
        shape.whole()
    } else {
        let Some(chosen) = Cuboid::of(read_words(&mut guest, part)?, shape) else {
            return Ok(Answer::new(INVALIDCALL));
        };
        chosen
    };
    texture_mut(objects, this.0)?.soil_box(chosen).ok_or(Halt::Broken(Broken::State("段の無いテクスチャ")))?;
    Ok(Answer::new(D3D_OK))
}
