//! 面とテクスチャの段の Lock と Unlock、書き換えた所を足すこと。
//!
//! 実機 (guest/d3d8lock.golden・d3d8init.golden): テクスチャの段は二重の Lock だけを何も書かずに拒み、Lock していない Unlock も D3D_OK。
//! 立体と自分の中身を持つ面は、拒む Lock で 0 を書き、Lock していない Unlock を拒む。

use sake_core::end::Broken;
use sake_raster::geom::Rect;
use sake_winapi::args::{ComObject, Flags, Index, ValueType};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::cases::D3d8Case;
use super::image::{Area, LOCK_NO_DIRTY_UPDATE, LOCK_READONLY, LockFlags, Manner, POOL_SYSTEMMEM, Placed, Shape, Span, takes_flags};
use super::query::{Pictured, Shaped, Textured};
use super::resource::Resourcing;
use super::texture::{Mips, Subresource};
use super::update::Layout;
use super::words::{read_words, write_words};
use crate::common::table::Table;
use crate::common::{D3D_OK, Dirty, INVALIDCALL};

#[cfg(test)]
mod tests;

/// 一つの面か段の、Lock が読み書きする所。
pub struct Latch<'a> {
    /// 形。
    pub shape: Shape,
    /// 画素の先頭の番地。CPU が Lock できない面は `None`。
    pub base: Option<Va>,
    /// Lock しているか。
    pub locked: &'a mut bool,
    /// 描画が読む画素の写し。
    pub seen: &'a mut Option<Vec<u8>>,
}

/// Lock の方法が種類に尋ねること。
pub trait Latching: Shaped {
    /// `level` が `None` なら自分の中身を持つ面、他はテクスチャの `level` 番目の段。
    fn latch(&mut self, level: Option<usize>) -> Option<Latch<'_>>;

    /// テクスチャの、面ごとの書き換えた所。
    fn marks(&mut self) -> Option<&mut Vec<Dirty<Area>>>;
}

/// Lock する面か段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    /// 自分の中身を持つ面。
    Own(u32),
    /// テクスチャの段。
    Level {
        texture: u32,
        index: usize,
    },
}

fn not_object() -> Halt {
    Halt::Refused(D3d8Case::NotDirect3dObject.into())
}

fn no_level() -> Halt {
    Halt::Refused(D3d8Case::LevelIndex.into())
}

const fn invalid() -> Result<Answer, Halt> {
    Ok(Answer::new(INVALIDCALL))
}

/// テクスチャ `texture` の段の並びと種類。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: 段の並び @test(tests::only_a_texture_has_levels)
fn mips<K: Latching>(objects: &mut Table<K>, texture: u32) -> Result<Mips, Halt> {
    let Textured { layout, levels, .. } = objects.get_mut(&texture).and_then(|object| object.kind.textured()).ok_or_else(not_object)?;
    Ok(Mips { layout, levels })
}

/// 面か立体の段のオブジェクト `this` の指す所。
///
/// # 契約
/// - 拒む: 面でも段でもなければ止まる
/// - 後: 段の面ならテクスチャの段 @test(tests::a_level_object_locks_its_texture)
fn spot<K: Latching>(objects: &Table<K>, this: ComObject) -> Result<Spot, Halt> {
    match objects.get(&this.0).ok_or_else(not_object)?.kind.pictured() {
        Pictured::Surface(_) => Ok(Spot::Own(this.0)),
        Pictured::Level { texture, index } => Ok(Spot::Level { texture, index }),
        Pictured::Other => Err(not_object()),
    }
}

/// `spot` の中身と Lock の作法。
///
/// # 契約
/// - 拒む: 面でもテクスチャでもないか、無い段なら止まる
/// - 後: 立体はボックスの作法、他のテクスチャは緩い作法、自分の中身を持つ面は厳しい作法 @test(tests::a_surface_wants_a_lock_before_unlocking)
fn latch<K: Latching>(objects: &mut Table<K>, spot: Spot) -> Result<(Latch<'_>, Manner), Halt> {
    match spot {
        Spot::Own(this) => {
            let found = objects.get_mut(&this).and_then(|object| object.kind.latch(None)).ok_or_else(not_object)?;
            Ok((found, Manner::Strict))
        }
        Spot::Level { texture, index } => {
            let manner = if mips(objects, texture)?.layout == Layout::Volume { Manner::Boxed } else { Manner::Loose };
            let found = objects.get_mut(&texture).and_then(|object| object.kind.latch(Some(index))).ok_or_else(no_level)?;
            Ok((found, manner))
        }
    }
}

/// `part` の RECT か D3DBOX (`manner` がボックス) の範囲。`part` が 0 なら形 `shape` の全て。
///
/// # 契約
/// - 拒む: 読めなければ止まる
/// - 後: 読んだ範囲 @test(tests::a_lock_answers_where_the_part_starts)
fn read_span(guest: &mut Guest<'_>, part: Va, shape: Shape, volume: bool) -> Result<Span, Halt> {
    let end = |size: u32| i32::try_from(size).map_err(|_| Halt::Broken(Broken::State("面の大きさ")));
    if part.get() == 0 {
        return Ok(Span { rect: Rect { left: 0, top: 0, right: end(shape.width)?, bottom: end(shape.height)? }, front: 0, back: end(shape.depth)? });
    }
    if !volume {
        let [left, top, right, bottom] = read_words(guest, part)?.map(u32::cast_signed);
        return Ok(Span { rect: Rect { left, top, right, bottom }, front: 0, back: 1 });
    }
    let [left, top, right, bottom, front, back] = read_words(guest, part)?.map(u32::cast_signed);
    Ok(Span { rect: Rect { left, top, right, bottom }, front, back })
}

/// テクスチャ `texture` の段 `index` の範囲 `span` を書き換えた所に足す。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: SYSTEMMEM のテクスチャの (立方体なら面ごとの) 初めの段なら、範囲の段の中の部分を足した。他は何も変えない @test(tests::only_system_memory_first_levels_are_marked)
fn touch<K: Latching>(objects: &mut Table<K>, texture: u32, index: usize, span: &Span) -> Result<(), Halt> {
    let mips = mips(objects, texture)?;
    let kind = &mut objects.get_mut(&texture).ok_or_else(not_object)?.kind;
    let Some(first) = kind.level_shape(0).filter(|shape| shape.pool == POOL_SYSTEMMEM) else {
        return Ok(());
    };
    let marks = kind.marks().ok_or_else(not_object)?;
    for (face, dirty) in (0..).zip(marks.iter_mut()) {
        if let (true, Some(part)) = (mips.index(Subresource { face, level: 0 }) == Some(index), span.within(first)) {
            dirty.add(first.area(), part);
        }
    }
    Ok(())
}

/// Lock の引数。
#[derive(Clone, Copy)]
struct Request {
    out: Va,
    part: Va,
    flags: u32,
}

/// `spot` を Lock する。立体なら行と一枚の幅と番地、面なら行の幅と番地を書く。
///
/// # 契約
/// - 拒む: 無い段、読めない矩形、書けない出力先なら止まる
/// - 後: Lock して D3D_OK。拒む頼みは INVALIDCALL で、Lock している緩い作法の段だけは何も書かず、他は 0 を書く @test(tests::a_lock_answers_where_the_part_starts) @test(tests::a_surface_wants_a_lock_before_unlocking)
/// - 失敗: 変えうる objects — 書いた後で段を引けずに止まる
fn lock<K: Latching>(state: Resourcing<'_, K>, spot: Spot, Request { out, part, flags }: Request) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let (found, manner) = latch(objects, spot)?;
    let (shape, base, locked) = (found.shape, found.base, *found.locked);
    if (locked, manner) == (true, Manner::Loose) {
        return invalid();
    }
    let volume = manner == Manner::Boxed;
    let span = read_span(&mut guest, part, shape, volume)?;
    let words = |pitch: u32, slice: u32, bits: u32| if volume { vec![pitch, slice, bits] } else { vec![pitch, bits] };
    let fits = manner == Manner::Loose || part.get() == 0 || span.fits(shape);
    let Some(base) = base.filter(|_| !locked && takes_flags(manner, shape.pool, LockFlags(flags)) && fits) else {
        write_words(&mut guest, out, &words(0, 0, 0))?;
        return invalid();
    };
    let Placed { pitch, slice, bits } = span.placed(shape, base.get()).ok_or(Halt::Broken(Broken::State("Lock の番地")))?;
    write_words(&mut guest, out, &words(pitch, slice, bits))?;
    let writes = flags & (LOCK_READONLY | LOCK_NO_DIRTY_UPDATE) == 0;
    let found = latch(objects, spot)?.0;
    *found.locked = true;
    if writes {
        *found.seen = None;
    }
    if let (Spot::Level { texture, index }, true) = (spot, writes) {
        touch(objects, texture, index, &span)?;
    }
    Ok(Answer::new(D3D_OK))
}

/// `spot` の Lock を解く。
///
/// # 契約
/// - 拒む: 無い段なら止まる
/// - 後: Lock していない。Lock できない段と、緩くない作法で Lock していない段は INVALIDCALL、他は D3D_OK @test(tests::a_surface_wants_a_lock_before_unlocking)
fn unlock<K: Latching>(objects: &mut Table<K>, spot: Spot) -> Result<Answer, Halt> {
    let (found, manner) = latch(objects, spot)?;
    let refused = found.base.is_none() || (!*found.locked && manner != Manner::Loose);
    *found.locked = false;
    Ok(Answer::new(if refused { INVALIDCALL } else { D3D_OK }))
}

/// 平らか立体のテクスチャ `this` の `level` 番目の段。
///
/// # 契約
/// - 拒む: テクスチャでないか、無い段 (実機は落ちる) なら止まる
/// - 後: 段の場所 @test(tests::only_a_texture_has_levels)
fn flat_level<K: Latching>(objects: &mut Table<K>, this: ComObject, level: Index) -> Result<Spot, Halt> {
    let index = mips(objects, this.0)?.index(Subresource { face: 0, level: level.0 }).ok_or_else(no_level)?;
    Ok(Spot::Level { texture: this.0, index })
}

/// 立方体のテクスチャ `this` の、面 `face` の `level` 番目の段。
///
/// # 契約
/// - 拒む: テクスチャでないか、無い段 (実機は落ちる) なら止まる
/// - 後: 段の場所。無い面なら `None` @test(tests::a_missing_face_is_invalid)
fn face_level<K: Latching>(objects: &mut Table<K>, this: ComObject, face: ValueType, level: Index) -> Result<Option<Spot>, Halt> {
    let mips = mips(objects, this.0)?;
    if face.0 >= Layout::Cube.faces() {
        return Ok(None);
    }
    let index = mips.index(Subresource { face: face.0, level: level.0 }).ok_or_else(no_level)?;
    Ok(Some(Spot::Level { texture: this.0, index }))
}

/// IDirect3DTexture8::LockRect — 立体の LockBox も同じ。
///
/// # 契約
/// - 拒む: テクスチャでない、無い段、読めない引数、書けない出力先なら止まる
/// - 後: 段の Lock の答え @test(tests::only_system_memory_first_levels_are_marked)
///
/// # Errors
/// 上の拒む場合。
pub fn lock_texture<K: Latching>(state: Resourcing<'_, K>, (this, level, out, part, flags): (ComObject, Index, Va, Va, Flags)) -> Result<Answer, Halt> {
    let spot = flat_level(state.objects, this, level)?;
    lock(state, spot, Request { out, part, flags: flags.0 })
}

/// IDirect3DTexture8::UnlockRect — 立体の UnlockBox も同じ。
///
/// # 契約
/// - 拒む: テクスチャでないか、無い段なら止まる
/// - 後: 段の Unlock の答え @test(tests::only_system_memory_first_levels_are_marked)
///
/// # Errors
/// 上の拒む場合。
pub fn unlock_texture<K: Latching>(state: Resourcing<'_, K>, (this, level): (ComObject, Index)) -> Result<Answer, Halt> {
    let spot = flat_level(state.objects, this, level)?;
    unlock(state.objects, spot)
}

/// IDirect3DCubeTexture8::LockRect。
///
/// # 契約
/// - 拒む: テクスチャでない、無い段、読めない引数、書けない出力先なら止まる
/// - 後: 面の段の Lock の答え。無い面は何も書かず INVALIDCALL @test(tests::a_missing_face_is_invalid)
///
/// # Errors
/// 上の拒む場合。
pub fn lock_cube<K: Latching>(state: Resourcing<'_, K>, (this, face, level, out, part, flags): (ComObject, ValueType, Index, Va, Va, Flags)) -> Result<Answer, Halt> {
    let Some(spot) = face_level(state.objects, this, face, level)? else {
        return invalid();
    };
    lock(state, spot, Request { out, part, flags: flags.0 })
}

/// IDirect3DCubeTexture8::UnlockRect。
///
/// # 契約
/// - 拒む: テクスチャでないか、無い段なら止まる
/// - 後: 面の段の Unlock の答え。無い面は INVALIDCALL @test(tests::a_missing_face_is_invalid)
///
/// # Errors
/// 上の拒む場合。
pub fn unlock_cube<K: Latching>(state: Resourcing<'_, K>, (this, face, level): (ComObject, ValueType, Index)) -> Result<Answer, Halt> {
    let Some(spot) = face_level(state.objects, this, face, level)? else {
        return invalid();
    };
    unlock(state.objects, spot)
}

/// IDirect3DSurface8::LockRect — 立体の段の LockBox も同じ。
///
/// # 契約
/// - 拒む: 面でない、読めない引数、書けない出力先なら止まる
/// - 後: 面の Lock の答え @test(tests::a_surface_wants_a_lock_before_unlocking)
///
/// # Errors
/// 上の拒む場合。
pub fn lock_surface<K: Latching>(state: Resourcing<'_, K>, (this, out, part, flags): (ComObject, Va, Va, Flags)) -> Result<Answer, Halt> {
    let spot = spot(state.objects, this)?;
    lock(state, spot, Request { out, part, flags: flags.0 })
}

/// IDirect3DSurface8::UnlockRect — 立体の段の UnlockBox も同じ。
///
/// # 契約
/// - 拒む: 面でなければ止まる
/// - 後: 面の Unlock の答え @test(tests::a_surface_wants_a_lock_before_unlocking)
///
/// # Errors
/// 上の拒む場合。
pub fn unlock_surface<K: Latching>(state: Resourcing<'_, K>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let spot = spot(state.objects, this)?;
    unlock(state.objects, spot)
}

/// テクスチャ `this` の面 `face` の初めの段の `part` (RECT か D3DBOX、0 なら全体) を書き換えた所に足す。
///
/// # 契約
/// - 拒む: テクスチャでないか、読めなければ止まる
/// - 後: 段の中の範囲なら足して D3D_OK。外へ出る範囲は INVALIDCALL @test(tests::an_outside_part_is_not_marked)
fn add_dirty<K: Latching>(state: Resourcing<'_, K>, this: ComObject, face: u32, part: Va) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let mips = mips(objects, this.0)?;
    let index = mips.index(Subresource { face, level: 0 }).ok_or_else(no_level)?;
    let first = objects.get(&this.0).and_then(|object| object.kind.level_shape(0)).ok_or(Halt::Broken(Broken::State("段の無いテクスチャ")))?;
    let span = read_span(&mut guest, part, first, mips.layout == Layout::Volume)?;
    if part.get() != 0 && !span.fits(first) {
        return invalid();
    }
    touch(objects, this.0, index, &span)?;
    *latch(objects, Spot::Level { texture: this.0, index })?.0.seen = None;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DTexture8::AddDirtyRect — 立体の AddDirtyBox も同じ。
///
/// # 契約
/// - 拒む: テクスチャでないか、読めない引数なら止まる
/// - 後: 範囲を書き換えた所に足して D3D_OK。外へ出る範囲は INVALIDCALL @test(tests::an_outside_part_is_not_marked)
///
/// # Errors
/// 上の拒む場合。
pub fn add_dirty_rect<K: Latching>(state: Resourcing<'_, K>, (this, part): (ComObject, Va)) -> Result<Answer, Halt> {
    add_dirty(state, this, 0, part)
}

/// IDirect3DCubeTexture8::AddDirtyRect。
///
/// # 契約
/// - 拒む: テクスチャでないか、読めない引数なら止まる
/// - 後: 範囲を足して D3D_OK。無い面か外へ出る範囲は INVALIDCALL @test(tests::a_missing_face_is_invalid)
///
/// # Errors
/// 上の拒む場合。
pub fn add_dirty_cube<K: Latching>(state: Resourcing<'_, K>, (this, face, part): (ComObject, ValueType, Va)) -> Result<Answer, Halt> {
    mips(state.objects, this.0)?;
    if face.0 >= Layout::Cube.faces() {
        return invalid();
    }
    add_dirty(state, this, face.0, part)
}
