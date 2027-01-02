//! 面とテクスチャの段の Lock と、書き換えた所の記録。立体は [`volume`]。
//!
//! 実機 (guest/d3d9init.golden、guest/d3d9tex.golden): Lock か GetDC をした面をもう一度 Lock すると D3DERR_INVALIDCALL で何も
//! 書かず、Lock できない面は D3DERR_INVALIDCALL で 0 を二つ書く。書くための Lock は、テクスチャの一番大きい段の矩形を汚す。作ったばかりの
//! テクスチャは全体が書き換えた所で、矩形は六つまで別々に覚え、七つ目 (同じ矩形でも数える) からは全体を書き換えた所にする。
//! 記録は立方体の面ごとで、一番大きい段だけのもの (guest/d3d9cube.golden)。

use sake_core::end::Broken;
use sake_raster::geom::{Rect, Size};
use sake_winapi::args::{ComObject, Flags, Index, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::bits::{lock_part, lockable};
use super::calling::{Calling, raise_words, read_words, refused, write_words};
use super::cases::D3d9Case;
use super::image::Hold;
use super::lookup::{image, texture, texture_mut};
use super::sizes::Array;
use self::spot::Spot;
use super::image::window::Opening;
use super::texture::{Numbers, Place};
use crate::common::{D3D_OK, INVALIDCALL};

pub mod spot;
pub mod volume;
mod window;
#[cfg(test)]
mod tests;

/// D3DLOCK_READONLY。
const LOCK_READONLY: u32 = 0x10;
/// D3DLOCK_NOSYSLOCK。
const LOCK_NOSYSLOCK: u32 = 0x800;
/// D3DLOCK_DISCARD。
const LOCK_DISCARD: u32 = 0x2000;
/// D3DLOCK_NO_DIRTY_UPDATE。
const LOCK_NO_DIRTY_UPDATE: u32 = 0x8000;
/// D3DRTYPE_SURFACE。
const TYPE_SURFACE: u32 = 1;

/// Lock の旗を、測った組か確かめる。
///
/// # 契約
/// - 拒む: 測っていない旗の組なら止まる
/// - 後: READONLY・NOSYSLOCK・NO_DIRTY_UPDATE の組か、DISCARD だけ @test(tests::only_measured_lock_flags_are_taken)
fn known_lock(flags: u32) -> Result<(), Halt> {
    let plain = flags & !(LOCK_READONLY | LOCK_NOSYSLOCK | LOCK_NO_DIRTY_UPDATE) == 0;
    if plain || flags == LOCK_DISCARD { Ok(()) } else { Err(refused(D3d9Case::LockFlags)) }
}

/// Lock の旗が、書き換えた所に加えない組か。
const fn keeps_clean(flags: u32) -> bool {
    flags & (LOCK_READONLY | LOCK_NO_DIRTY_UPDATE) != 0
}

/// 面を Lock し、D3DLOCKED_RECT (行の幅と左上の画素の番地) を `out` に書く。
///
/// # 契約
/// - 拒む: 面でない、Lock できる深度の面、測っていない旗、左上が面の外の矩形、読めない矩形なら止まる
/// - 後: 書けない出力先ならアクセス違反の例外で、面は変わらない。D3D_OK なら面は Lock され、`out` は行の幅と `rect` の左上の画素の番地。READONLY も NO_DIRTY_UPDATE も無ければその矩形が汚れる。INVALIDCALL なら面は変わらない @test(tests::a_lock_hands_out_the_corner) @test(tests::a_write_lock_soils_the_largest_level)
/// - 順序: `out` に書いてから Lock した印を付ける
fn lock(state: Calling<'_>, spot: Spot, (out, rect, flags): (Va, Va, u32)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let image = spot.image(objects)?;
    if !image.idle() {
        return Ok(Answer::new(INVALIDCALL));
    }
    if let Opening::Window(base) = image.opening {
        return window::lock(Calling { objects, guest }, spot, base, (out, rect, flags));
    }
    let Some(base) = image.memory() else {
        if image.opening == Opening::Depth {
            return Err(refused(D3d9Case::LockTarget));
        }
        raise_words(&mut guest, out, &[0, 0])?;
        return Ok(Answer::new(INVALIDCALL));
    };
    known_lock(flags)?;
    let shape = image.shape;
    let pitch = shape.row_bytes().ok_or(Halt::Broken(Broken::State("面の行の幅")))?;
    let (corner, part) = if rect.get() == 0 {
        (0, shape.bounds())
    } else {
        let [left, top, right, bottom] = read_words(&mut guest, rect)?.map(u32::cast_signed);
        let inside = lock_part(&Rect { left, top, right, bottom }, Size { width: shape.width, height: shape.height }).ok_or_else(|| refused(D3d9Case::LockOutside))?;
        (shape.offset(inside, pitch).ok_or(Halt::Broken(Broken::State("Lock の左上の画素の位置")))?, inside)
    };
    let bits = Array { base: base.get(), stride: 1 }.at(corner).ok_or(Halt::Broken(Broken::State("Lock の左上の画素の番地")))?;
    raise_words(&mut guest, out, &[pitch, bits])?;
    spot.image_mut(objects)?.hold = Hold::Locked;
    if !keeps_clean(flags) {
        spot.soil(objects, part)?;
    }
    Ok(Answer::new(D3D_OK))
}

/// 面の Lock を解く。窓を見せる面の他は、Lock していなくても D3D_OK。貸した DC は変わらない。
///
/// # 契約
/// - 拒む: 面でなければ止まる
/// - 後: 面は Lock していない @test(tests::a_lock_hands_out_the_corner)
fn unlock(state: Calling<'_>, spot: Spot) -> Result<Answer, Halt> {
    let Calling { objects, guest } = state;
    if let Opening::Window(base) = spot.image(objects)?.opening {
        return window::unlock(Calling { objects, guest }, spot, base);
    }
    spot.image_mut(objects)?.release_lock();
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DSurface9::GetType — D3DRTYPE_SURFACE。
///
/// # 契約
/// - 拒む: 面でなければ止まる
/// - 後: 1 @test(tests::a_surface_says_what_it_is)
pub fn surface_type(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    image(state.objects, this.0)?;
    Ok(Answer::new(TYPE_SURFACE))
}

/// IDirect3DSurface9::GetDesc。
///
/// # 契約
/// - 拒む: 面でないか、書けない出力先なら止まる
/// - 後: `out` に D3DSURFACE_DESC @test(tests::a_surface_says_what_it_is)
pub fn get_surface_desc(state: Calling<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let desc = image(objects, this.0)?.desc();
    write_words(&mut guest, out, &desc)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DSurface9::LockRect。
///
/// # 契約
/// - 拒む: [`lock`] の拒むものなら止まる
/// - 後: [`lock`] @test(tests::a_lock_hands_out_the_corner)
pub fn lock_surface(state: Calling<'_>, (this, out, rect, flags): (ComObject, Va, Va, Flags)) -> Result<Answer, Halt> {
    lock(state, Spot::Surface(this.0), (out, rect, flags.0))
}

/// IDirect3DSurface9::UnlockRect。
///
/// # 契約
/// - 拒む: 面でなければ止まる
/// - 後: 面は Lock していない @test(tests::a_lock_hands_out_the_corner)
pub fn unlock_surface(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    unlock(state, Spot::Surface(this.0))
}

/// テクスチャ `this` の場所 `place` の段の Lock。
///
/// # 契約
/// - 拒む: テクスチャでないか、[`lock`] の拒むものなら止まる
/// - 後: 面か段が無ければ INVALIDCALL、在ればその段の [`lock`] @test(tests::a_missing_level_is_refused)
fn lock_level(state: Calling<'_>, this: u32, place: Place, args: (Va, Va, u32)) -> Result<Answer, Halt> {
    match texture(state.objects, this)?.level(place) {
        Some(_) => lock(state, Spot::Level(this, place), args),
        None => Ok(Answer::new(INVALIDCALL)),
    }
}

/// テクスチャ `this` の場所 `place` の段の Lock を解く。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: 面か段が無ければ INVALIDCALL、在れば段は Lock していない @test(tests::a_missing_level_is_refused)
fn unlock_level(state: Calling<'_>, this: u32, place: Place) -> Result<Answer, Halt> {
    match texture(state.objects, this)?.level(place) {
        Some(_) => unlock(state, Spot::Level(this, place)),
        None => Ok(Answer::new(INVALIDCALL)),
    }
}

/// IDirect3DTexture9::LockRect。
///
/// # 契約
/// - 拒む: [`lock_level`] の拒むものなら止まる
/// - 後: 段 `level` の [`lock_level`] @test(tests::a_missing_level_is_refused)
pub fn lock_texture(state: Calling<'_>, (this, level, out, rect, flags): (ComObject, Index, Va, Va, Flags)) -> Result<Answer, Halt> {
    lock_level(state, this.0, Place::of(Numbers { face: 0, level: level.0 }), (out, rect, flags.0))
}

/// IDirect3DTexture9::UnlockRect。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: 段 `level` の [`unlock_level`] @test(tests::a_missing_level_is_refused)
pub fn unlock_texture(state: Calling<'_>, (this, level): (ComObject, Index)) -> Result<Answer, Halt> {
    unlock_level(state, this.0, Place::of(Numbers { face: 0, level: level.0 }))
}

/// IDirect3DCubeTexture9::LockRect。
///
/// # 契約
/// - 拒む: [`lock_level`] の拒むものなら止まる
/// - 後: 面 `face` の段 `level` の [`lock_level`] @test(tests::a_missing_level_is_refused)
pub fn lock_cube(state: Calling<'_>, (this, face, level, out, rect, flags): (ComObject, ValueType, Index, Va, Va, Flags)) -> Result<Answer, Halt> {
    lock_level(state, this.0, Place::of(Numbers { face: face.0, level: level.0 }), (out, rect, flags.0))
}

/// IDirect3DCubeTexture9::UnlockRect。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: 面 `face` の段 `level` の [`unlock_level`] @test(tests::a_missing_level_is_refused)
pub fn unlock_cube(state: Calling<'_>, (this, face, level): (ComObject, ValueType, Index)) -> Result<Answer, Halt> {
    unlock_level(state, this.0, Place::of(Numbers { face: face.0, level: level.0 }))
}

/// 場所 `place` (一番大きい段) の、番地 `rect` の矩形を汚す。AddDirtyRect の本体。
///
/// # 契約
/// - 拒む: テクスチャでないか、読めない矩形なら止まる
/// - 後: NULL なら全体、面に収まる空でない矩形ならその矩形が書き換えた所に加わって D3D_OK、他の矩形と無い面は INVALIDCALL で何も変わらない @test(tests::a_dirty_rect_stays_inside_the_level)
fn soil_rect(state: Calling<'_>, this: u32, place: Place, rect: Va) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let Some(shape) = texture(objects, this)?.image(place).map(|image| image.shape) else {
        return Ok(Answer::new(INVALIDCALL));
    };
    let part = if rect.get() == 0 {
        shape.bounds()
    } else {
        let [left, top, right, bottom] = read_words(&mut guest, rect)?.map(u32::cast_signed);
        let Some(part) = lockable(&Rect { left, top, right, bottom }, Size { width: shape.width, height: shape.height }) else {
            return Ok(Answer::new(INVALIDCALL));
        };
        // DXT の矩形は、四つの端がどれも塊の境 (guest/d3d9format.golden)。
        let (side, _) = shape.cell();
        if [part.left, part.top, part.right, part.bottom].iter().any(|edge| !edge.is_multiple_of(side)) {
            return Ok(Answer::new(INVALIDCALL));
        }
        part
    };
    texture_mut(objects, this)?.soil(place.face, part).ok_or(Halt::Broken(Broken::State("段の無いテクスチャ")))?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DTexture9::AddDirtyRect。
///
/// # 契約
/// - 拒む: テクスチャでないか、読めない矩形なら止まる
/// - 後: [`soil_rect`] @test(tests::a_dirty_rect_stays_inside_the_level)
pub fn add_dirty_rect(state: Calling<'_>, (this, rect): (ComObject, Va)) -> Result<Answer, Halt> {
    soil_rect(state, this.0, Place::FIRST, rect)
}

/// IDirect3DCubeTexture9::AddDirtyRect。
///
/// # 契約
/// - 拒む: テクスチャでないか、読めない矩形なら止まる
/// - 後: 面 `face` の [`soil_rect`] @test(tests::a_dirty_rect_stays_inside_the_level)
pub fn add_dirty_cube_rect(state: Calling<'_>, (this, face, rect): (ComObject, ValueType, Va)) -> Result<Answer, Halt> {
    soil_rect(state, this.0, Place::of(Numbers { face: face.0, level: 0 }), rect)
}
