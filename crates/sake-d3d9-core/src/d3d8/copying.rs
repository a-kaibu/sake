//! 面から面への写し (CopyRects) と、SYSTEMMEM のテクスチャの書き換えた所の写し (UpdateTexture)。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden・d3d8reset.golden): CopyRects は同じ形式の別の面の間だけ。UpdateTexture が写すのは
//! 初めの段の書き換えた範囲だけで、細かくない段は範囲の座標を段の数だけ半分にした所。写した後は書き換えた所が無くなる。

use sake_core::end::Broken;
use sake_raster::geom::{Point, Rect};
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::cases::D3d8Case;
use super::clear::Listed;
use super::copy::{Between, Move, settle};
use super::fixed::{Deviced, device};
use super::image::{Area, Copying, POOL_DEFAULT, POOL_MANAGED, POOL_SYSTEMMEM, Shape, Span};
use super::lock::Latching;
use super::lock::spot::{Spot, latch, mips, spot, touch};
use super::pixels::{load, store};
use super::resource::Resourcing;
use super::update::{Chain, Layout, Read, Update, Written, copy_area, level_part};
use super::words::read_words;
use crate::common::table::Table;
use crate::common::{D3D_OK, Dirty, INVALIDCALL};

#[cfg(test)]
mod tests;

/// D3DFMT_A8R8G8B8。
const A8R8G8B8: u32 = 21;
/// D3DFMT_X8R8G8B8。
const X8R8G8B8: u32 = 22;

fn refused(case: D3d8Case) -> Halt {
    Halt::Refused(case.into())
}

const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 写しの並びの置き場所。
#[derive(Clone, Copy)]
struct Asked {
    rects: Va,
    points: Va,
    count: u32,
}

/// `count` 個の矩形と行き先の点 (0 なら同じ所) を読む。
///
/// # 契約
/// - 拒む: 読めなければ止まる
/// - 後: 写しの並び @test(tests::rectangles_are_copied)
fn read_moves(guest: &mut Guest<'_>, Asked { rects, points, count }: Asked) -> Result<Vec<Move>, Halt> {
    let mut moves = Vec::new();
    for index in 0..count {
        let at = |base: Va, size: u32| Listed { base: base.get(), index, size }.address().map(Va::new).ok_or_else(|| refused(D3d8Case::UnreadableArgs));
        let [left, top, right, bottom] = read_words(guest, at(rects, 16)?)?.map(u32::cast_signed);
        let corner = if points.get() == 0 {
            (left, top)
        } else {
            let [x, y] = read_words(guest, at(points, 8)?)?.map(u32::cast_signed);
            (x, y)
        };
        moves.push((Rect { left, top, right, bottom }, corner));
    }
    Ok(moves)
}

/// 面全体を左上へ写すもの。
fn whole(shape: Shape) -> Result<Move, Halt> {
    let end = |side: u32| i32::try_from(side).map_err(|_| broken("面の大きさ"));
    let bounds = shape.bounds();
    Ok((Rect { left: 0, top: 0, right: end(bounds.right)?, bottom: end(bounds.bottom)? }, (0, 0)))
}

/// IDirect3DDevice8::CopyRects。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 か面でない、Lock している面、深度の面、先より大きい元の全体、立方体の DEFAULT でない段か MANAGED の小さい段か SCRATCH の段への写し、読めない引数なら止まる
/// - 後: 矩形を写して D3D_OK。矩形が NULL なら元の全てを左上へ、矩形があって数が 0 なら何も写さない。同じ面、違う形式、面から出るか空の矩形は何も写さず INVALIDCALL @test(tests::rectangles_are_copied) @test(tests::a_bad_copy_is_refused)
/// - 後: SYSTEMMEM のテクスチャの初めの段へ写せたら、矩形が小さくても 0 個でも段の全体を書き換えた所にする @test(tests::a_copy_marks_the_whole_system_level) @test(sake::guests d3d8copytex::the_default_host_matches_windows)
/// - 失敗: 変えうる objects — 途中まで書いて止まる
///
/// # Errors
/// 上の拒む場合。
pub fn copy_rects<K: Latching + Deviced>(state: Resourcing<'_, K>, (this, source, rects, count, target, points): (ComObject, ComObject, Va, DataLength, ComObject, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    device(objects, this)?;
    let (from, into) = (spot(objects, source)?, spot(objects, target)?);
    let (first, locked) = surface(objects, from)?;
    let (second, held) = surface(objects, into)?;
    if source == target || first.format != second.format {
        return Ok(Answer::new(INVALIDCALL));
    }
    if locked || held {
        return Err(refused(D3d8Case::CopyHeld));
    }
    let level = match into {
        Spot::Level { texture, index } => Some((texture, index)),
        Spot::Own(_) => None,
    };
    if let Some((texture, index)) = level && !is_followed(mips(objects, texture)?.layout, second.pool, index) {
        return Err(refused(D3d8Case::CopyLevel));
    }
    let bounds = first.bounds();
    if rects.get() == 0 && (second.width < bounds.right || second.height < bounds.bottom) {
        return Err(refused(D3d8Case::CopyShape));
    }
    let moves = if rects.get() == 0 { vec![whole(first)?] } else { read_moves(&mut guest, Asked { rects, points, count: count.0 })? };
    let Some(moves) = moves.into_iter().map(|asked| settle(asked, Between { from: first, into: second })).collect::<Option<Vec<_>>>() else {
        return Ok(Answer::new(INVALIDCALL));
    };
    let pixels = load(objects, &mut guest, from)?;
    let mut copied = load(objects, &mut guest, into)?;
    let pitch = |shape: Shape| shape.rows().map(|(pitch, _)| pitch).ok_or_else(|| broken("面の行の幅"));
    for (part, at) in moves {
        Copying { from: &pixels, from_pitch: pitch(first)?, into_pitch: pitch(second)?, part, at: Point { x: at.0, y: at.1 } }.onto(&mut copied).ok_or_else(|| broken("写しの範囲"))?;
    }
    store(objects, &mut guest, into, copied)?;
    if let Some((texture, index)) = level {
        let (rect, _) = whole(second)?;
        touch(objects, texture, index, &Span { rect, front: 0, back: 1 })?;
    }
    Ok(Answer::new(D3D_OK))
}

/// 種類 `layout`、置き場所 `pool` のテクスチャの、`index` 番目の段への CopyRects の後の描画と UpdateTexture を、実機と同じにできるか。
/// 実機の MANAGED の描画は初めの段の書き換えで段を送り直すので、小さい段だけの書き換えは描画に出ない。
///
/// # 契約
/// - 後: DEFAULT の段と、平らな SYSTEMMEM の段と、平らな MANAGED の初めの段なら真 @test(tests::only_followed_levels_take_a_copy)
const fn is_followed(layout: Layout, pool: u32, index: usize) -> bool {
    match pool {
        POOL_DEFAULT => true,
        POOL_SYSTEMMEM => matches!(layout, Layout::Flat),
        POOL_MANAGED => matches!(layout, Layout::Flat) && index == 0,
        _ => false,
    }
}

/// `spot` の形と、Lock しているか。
fn surface<K: Latching>(objects: &mut Table<K>, spot: Spot) -> Result<(Shape, bool), Halt> {
    latch(objects, spot).map(|(found, _)| (found.shape, *found.locked))
}

/// テクスチャ `texture` の全ての段の並び。
///
/// # 契約
/// - 拒む: テクスチャでないか、段が欠けていれば止まる
/// - 後: 種類と段の数と、段の形 @test(tests::only_the_marked_part_is_updated)
fn chain<K: Latching>(objects: &mut Table<K>, texture: u32) -> Result<Chain, Halt> {
    let mips = mips(objects, texture)?;
    let kind = &objects.get(&texture).ok_or_else(|| refused(D3d8Case::NotDirect3dObject))?.kind;
    let count = mips.layout.faces().saturating_mul(mips.levels);
    let shapes = (0..count).map(|index| kind.level_shape(sake_num::host_len(index))).collect::<Option<Vec<_>>>().ok_or_else(|| broken("段の無いテクスチャ"))?;
    Ok(Chain { layout: mips.layout, levels: mips.levels, shapes })
}

/// 元と先のテクスチャの、同じ場所の段の組の写し。
#[derive(Clone, Copy)]
struct Levels {
    from: Spot,
    into: Spot,
    level: u32,
}

/// 元の段から先の段へ、初めの段の範囲 `parts` の分を写す。
///
/// # 契約
/// - 拒む: 段が無いか、読み書きできないか、範囲が先の段に収まらなければ止まる
/// - 後: 範囲の画素を写した @test(tests::only_the_marked_part_is_updated)
fn update_level<K: Latching>(objects: &mut Table<K>, guest: &mut Guest<'_>, Levels { from, into, level }: Levels, parts: &[Area]) -> Result<(), Halt> {
    let shapes = (surface(objects, from)?.0, surface(objects, into)?.0);
    let pixels = load(objects, guest, from)?;
    let mut copied = load(objects, guest, into)?;
    for part in parts {
        let part = level_part(*part, level, shapes.0).ok_or_else(|| broken("書き換えた所の段の範囲"))?;
        copy_area(Read { pixels: &pixels, shape: shapes.0 }, Written { pixels: &mut copied, shape: shapes.1 }, part).ok_or_else(|| broken("書き換えた所の写し"))?;
    }
    store(objects, guest, into, copied)
}

/// IDirect3DDevice8::UpdateTexture。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 かテクスチャでない、書き換えた所の残る測っていない形の組、測っていない形式の組、Lock している段なら止まる
/// - 後: 書き換えた所を写して D3D_OK。元が SYSTEMMEM でないか、先が DEFAULT でなければ INVALIDCALL @test(tests::only_the_marked_part_is_updated)
/// - 失敗: 変えうる objects — 記録を取り出した後か、途中の段まで写して止まる
///
/// # Errors
/// 上の拒む場合。
pub fn update_texture<K: Latching + Deviced>(state: Resourcing<'_, K>, (this, source, target): (ComObject, ComObject, ComObject)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    device(objects, this)?;
    mips(objects, source.0)?;
    mips(objects, target.0)?;
    let first = |objects: &Table<K>, texture: u32| objects.get(&texture).and_then(|object| object.kind.level_shape(0)).ok_or_else(|| broken("段の無いテクスチャ"));
    let (from, into) = (first(objects, source.0)?, first(objects, target.0)?);
    if (from.pool, into.pool) != (POOL_SYSTEMMEM, POOL_DEFAULT) {
        return Ok(Answer::new(INVALIDCALL));
    }
    if from.format != into.format && (from.format, into.format) != (A8R8G8B8, X8R8G8B8) {
        return Err(refused(D3d8Case::UpdateShape));
    }
    let marks = objects.get_mut(&source.0).and_then(|object| object.kind.marks()).ok_or_else(|| refused(D3d8Case::NotDirect3dObject))?;
    let faces: Vec<Vec<Area>> = marks.iter_mut().map(Dirty::take).collect();
    if faces.iter().all(Vec::is_empty) {
        return Ok(Answer::new(D3D_OK));
    }
    let update = Update { source: chain(objects, source.0)?, target: chain(objects, target.0)? };
    let skip = update.skipped().ok_or_else(|| refused(D3d8Case::UpdateShape))?;
    for (texture, count) in [(source.0, update.source.shapes.len()), (target.0, update.target.shapes.len())] {
        for index in 0..count {
            if surface(objects, Spot::Level { texture, index })?.1 {
                return Err(refused(D3d8Case::CopyHeld));
            }
        }
    }
    for (face, parts) in (0..).zip(&faces) {
        for pair in update.pairs(skip, face) {
            let levels = Levels { from: Spot::Level { texture: source.0, index: pair.from }, into: Spot::Level { texture: target.0, index: pair.into }, level: pair.level };
            update_level(objects, &mut guest, levels, parts)?;
        }
    }
    Ok(Answer::new(D3D_OK))
}
