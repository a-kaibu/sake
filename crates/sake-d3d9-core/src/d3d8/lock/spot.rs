//! Lock する面や段の指し方と、そこから借りる中身。

use sake_core::end::Broken;
use sake_raster::geom::Rect;
use sake_winapi::args::{ComObject, Index, ValueType};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::Latching;
use super::Latch;
use crate::common::INVALIDCALL;
use crate::common::table::Table;
use crate::d3d8::cases::D3d8Case;
use crate::d3d8::image::{Manner, POOL_MANAGED, POOL_SYSTEMMEM, Shape, Span, Held};
use crate::d3d8::query::{Pictured, Textured};
use crate::d3d8::texture::{Mips, Subresource};
use crate::d3d8::update::Layout;
use crate::d3d8::words::read_words;

/// Lock する面か段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::d3d8) enum Spot {
    /// 自分の中身を持つ面。
    Own(u32),
    /// テクスチャの段。
    Level {
        texture: u32,
        index: usize,
    },
}

pub(in crate::d3d8) fn not_object() -> Halt {
    Halt::Refused(D3d8Case::NotDirect3dObject.into())
}

pub(in crate::d3d8) fn no_level() -> Halt {
    Halt::Refused(D3d8Case::LevelIndex.into())
}

pub(in crate::d3d8) const fn invalid() -> Result<Answer, Halt> {
    Ok(Answer::new(INVALIDCALL))
}

/// テクスチャ `texture` の段の並びと種類。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: 段の並び @test(super::tests::only_a_texture_has_levels)
pub(in crate::d3d8) fn mips<K: Latching>(objects: &mut Table<K>, texture: u32) -> Result<Mips, Halt> {
    let Textured { layout, levels, .. } = objects.get_mut(&texture).and_then(|object| object.kind.textured()).ok_or_else(not_object)?;
    Ok(Mips { layout, levels })
}

/// 面か立体の段のオブジェクト `this` の指す所。
///
/// # 契約
/// - 拒む: 面でも段でもなければ止まる
/// - 後: 段の面ならテクスチャの段 @test(super::tests::a_level_object_locks_its_texture)
pub(in crate::d3d8) fn spot<K: Latching>(objects: &Table<K>, this: ComObject) -> Result<Spot, Halt> {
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
/// - 後: 立体はボックスの作法、他のテクスチャは緩い作法、自分の中身を持つ面は厳しい作法。`Held` は平らか否かと初めの段か @test(super::tests::a_surface_wants_a_lock_before_unlocking)
pub(in crate::d3d8) fn latch<K: Latching>(objects: &mut Table<K>, spot: Spot) -> Result<(Latch<'_>, Manner, Held), Halt> {
    match spot {
        Spot::Own(this) => {
            let found = objects.get_mut(&this).and_then(|object| object.kind.latch(None)).ok_or_else(not_object)?;
            Ok((found, Manner::Strict, Held::Own))
        }
        Spot::Level { texture, index } => {
            let layout = mips(objects, texture)?.layout;
            let manner = if layout == Layout::Volume { Manner::Boxed } else { Manner::Loose };
            let first = index == 0;
            let held = if layout == Layout::Flat { Held::Flat { first } } else { Held::Solid { first } };
            let found = objects.get_mut(&texture).and_then(|object| object.kind.latch(Some(index))).ok_or_else(no_level)?;
            Ok((found, manner, held))
        }
    }
}

/// `part` の RECT か D3DBOX (`manner` がボックス) の範囲。`part` が 0 なら形 `shape` の全て。
///
/// # 契約
/// - 拒む: 読めなければ止まる
/// - 後: 読んだ範囲 @test(super::tests::a_lock_answers_where_the_part_starts)
pub(in crate::d3d8) fn read_span(guest: &mut Guest<'_>, part: Va, shape: Shape, volume: bool) -> Result<Span, Halt> {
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
/// - 後: SYSTEMMEM か MANAGED のテクスチャの (立方体なら面ごとの) 初めの段なら、範囲の段の中の部分を足した。他は何も変えない @test(super::tests::only_copied_first_levels_are_marked)
pub(in crate::d3d8) fn touch<K: Latching>(objects: &mut Table<K>, texture: u32, index: usize, span: &Span) -> Result<(), Halt> {
    let mips = mips(objects, texture)?;
    let kind = &mut objects.get_mut(&texture).ok_or_else(not_object)?.kind;
    let Some(first) = kind.level_shape(0).filter(|shape| matches!(shape.pool, POOL_SYSTEMMEM | POOL_MANAGED)) else {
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

/// 平らか立体のテクスチャ `this` の `level` 番目の段。
///
/// # 契約
/// - 拒む: テクスチャでないか、無い段 (実機は落ちる) なら止まる
/// - 後: 段の場所 @test(super::tests::only_a_texture_has_levels)
pub(in crate::d3d8) fn flat_level<K: Latching>(objects: &mut Table<K>, this: ComObject, level: Index) -> Result<Spot, Halt> {
    let index = mips(objects, this.0)?.index(Subresource { face: 0, level: level.0 }).ok_or_else(no_level)?;
    Ok(Spot::Level { texture: this.0, index })
}

/// 立方体のテクスチャ `this` の、面 `face` の `level` 番目の段。
///
/// # 契約
/// - 拒む: テクスチャでないか、無い段 (実機は落ちる) なら止まる
/// - 後: 段の場所。無い面なら `None` @test(super::tests::a_missing_face_is_invalid)
pub(in crate::d3d8) fn face_level<K: Latching>(objects: &mut Table<K>, this: ComObject, face: ValueType, level: Index) -> Result<Option<Spot>, Halt> {
    let mips = mips(objects, this.0)?;
    if face.0 >= Layout::Cube.faces() {
        return Ok(None);
    }
    let index = mips.index(Subresource { face: face.0, level: level.0 }).ok_or_else(no_level)?;
    Ok(Some(Spot::Level { texture: this.0, index }))
}
