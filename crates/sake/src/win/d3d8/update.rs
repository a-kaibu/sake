//! UpdateTexture: SYSTEMMEM のテクスチャの書き換えた所を DEFAULT のテクスチャへ写す。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden・d3d8reset.golden): 写すのは初めの段の書き換えた範囲だけで、細かくない段は範囲の座標を
//! 段の数だけ半分にした (手前の端は切り捨て、奥の端は切り上げ) 所。立方体は面ごとに覚える。元の段が先の段より多ければ、多い分だけ細かい
//! 段を飛ばす。写した後は書き換えた所が無くなる。

use super::image::{Area, POOL_DEFAULT, POOL_SYSTEMMEM, Shape, Spot, copy_rows, load, packing, store};
use super::object::Level;
use super::texture::{Layout, Texture};
use super::{D3D_OK, D3d8, INVALIDCALL};
use crate::end::End;
use crate::guest::host_len;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d8Case;
use crate::win::ctx::Ctx;
use crate::win::d3d::Dirty;
use crate::win::geom::Rect;
use crate::win::state;

/// D3DFMT_A8R8G8B8。
const A8R8G8B8: u32 = 21;
/// D3DFMT_X8R8G8B8。
const X8R8G8B8: u32 = 22;

/// 初めの段の範囲 `part` の、`level` 段の形 `shape` での塊の範囲 (左右はバイト、上下は塊の行)。
///
/// # 契約
/// - 拒む: 並びの無い形式か、収まらなければ `None`
/// - 後: 座標を `level` 回半分にし (手前の端は切り捨て、奥の端は切り上げ)、塊の境へ広げた範囲 @test(sake::guests d3d8lock::the_default_host_matches_windows) @test(sake::guests d3d8reset::the_default_host_matches_windows) @kani(d3d8_dirty_levels)
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(Area, u32, Shape) -> Option<Area>)]
pub(super) fn level_part(part: Area, level: u32, shape: Shape) -> Option<Area> {
    let packing = packing(shape.format)?;
    let low = |at: u32| at.checked_shr(level);
    let high = |at: u32, end: u32| Some(at.div_ceil(1u32.checked_shl(level)?).min(end));
    let rect = Rect {
        left: low(part.rect.left)?.checked_div(packing.side)?.checked_mul(packing.bytes)?,
        top: low(part.rect.top)?.checked_div(packing.side)?,
        right: high(part.rect.right, shape.width)?.div_ceil(packing.side).checked_mul(packing.bytes)?,
        bottom: high(part.rect.bottom, shape.height)?.div_ceil(packing.side),
    };
    Some(Area { rect, front: low(part.front)?, back: high(part.back, shape.depth)? })
}

/// 画素 `pixels` の、形 `shape` の `slice` 枚目から後ろのバイトの位置。
///
/// # 契約
/// - 拒む: 並びの無い形式か、収まらなければ `None`
/// - 後: 一枚のバイト数の `slice` 倍 @test(sake::guests d3d8reset::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(Shape, u32) -> Option<usize>)]
fn slice_at(shape: Shape, slice: u32) -> Option<usize> {
    let (pitch, rows) = shape.rows().ok()?;
    Some(host_len(pitch.checked_mul(rows)?.checked_mul(slice)?))
}

/// 画素 `from` (形 `shapes.0`) の塊の範囲 `part` を、画素 `into` (形 `shapes.1`) の同じ所へ写す。
///
/// # 契約
/// - 拒む: 画素の並びの外へ出れば `None`
/// - 後: 範囲の全ての塊を写した @test(sake::guests d3d8reset::the_default_host_matches_windows)
/// - 変える: into
/// - 失敗: 変えうる into — 途中の行まで写して止まる
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(&[u8], &mut [u8], (Shape, Shape), Area) -> Option<()>)]
fn copy_area(from: &[u8], into: &mut [u8], shapes: (Shape, Shape), part: Area) -> Option<()> {
    let pitches = (shapes.0.rows().ok()?.0, shapes.1.rows().ok()?.0);
    for slice in part.front..part.back {
        let source = from.get(slice_at(shapes.0, slice)?..)?;
        let target = into.get_mut(slice_at(shapes.1, slice)?..)?;
        copy_rows(source, target, pitches, part.rect, (part.rect.left, part.rect.top))?;
    }
    Some(())
}

/// 元 `from` の飛ばす段の数。
///
/// # 契約
/// - 拒む: 測っていない形の組なら `None`
/// - 後: 元の段が多い分。種類が同じで、初めの段の大きさか、飛ばした後の初めの段の大きさが同じ平らなテクスチャか、形の全て同じテクスチャの組だけ @test(sake::guests d3d8reset::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない (形を比べるだけ)
#[flux_rs::spec(fn(&Texture, &Texture) -> Option<u32>)]
fn skipped(from: &Texture, into: &Texture) -> Option<u32> {
    let skip = from.levels.saturating_sub(into.levels);
    let size = |shape: Shape| (shape.width, shape.height, shape.depth);
    let (whole, target) = (size(from.first()?), size(into.first()?));
    let start = size(from.images.get(host_len(skip))?.shape);
    let known = match (from.layout, into.layout) {
        (Layout::Flat, Layout::Flat) => whole == target || start == target,
        (Layout::Cube, Layout::Cube) | (Layout::Volume, Layout::Volume) => whole == target && from.levels == into.levels,
        _ => false,
    };
    known.then_some(skip)
}

/// IDirect3DDevice8::UpdateTexture。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 かテクスチャでない、書き換えた所の残る測っていない形の組、測っていない形式の組、Lock している段なら `End`
/// - 後: 書き換えた所を写して D3D_OK。元が SYSTEMMEM でないか、先が DEFAULT でなければ INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows) @test(sake::guests d3d8reset::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記録を取り出した後か、途中の段まで写して止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn update_texture(ctx: &mut Ctx<'_, '_, D3d8>, (this, source, target): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::UpdateTexture";
    ctx.dll().device(API, this)?;
    let (from, into) = (ctx.dll().texture(API, source)?, ctx.dll().texture(API, target)?);
    let (first, second) = (from.first().ok_or(state("段の無いテクスチャ"))?, into.first().ok_or(state("段の無いテクスチャ"))?);
    if (first.pool, second.pool) != (POOL_SYSTEMMEM, POOL_DEFAULT) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let unmeasured = unsupported(API, D3d8Case::UpdateShape);
    if first.format != second.format && (first.format, second.format) != (A8R8G8B8, X8R8G8B8) {
        return Err(unmeasured);
    }
    let faces: Vec<Vec<Area>> = ctx.dll_mut().texture_mut(API, source)?.dirty.iter_mut().map(Dirty::take).collect();
    if faces.iter().all(Vec::is_empty) {
        return Ok(Reply::Return(D3D_OK));
    }
    let (from, into) = (ctx.dll().texture(API, source)?, ctx.dll().texture(API, target)?);
    let skip = skipped(from, into).ok_or(unmeasured)?;
    if from.images.iter().chain(&into.images).any(|image| image.locked) {
        return Err(unsupported(API, D3d8Case::CopyHeld));
    }
    let levels = (from.levels, into.levels);
    for (face, parts) in (0..).zip(&faces) {
        for level in skip..levels.0.min(skip.saturating_add(levels.1)) {
            let spots = (level_of(source, levels.0, face, level), level_of(target, levels.1, face, level.saturating_sub(skip)));
            update_level(ctx, API, spots, level, parts)?;
        }
    }
    Ok(Reply::Return(D3D_OK))
}

/// `levels` 段ずつのテクスチャ `texture` の、面 `face` の `level` 番目の段。
///
/// # 契約
/// - 後: 面ごとに続く並びでの番号の段 @test(sake::guests d3d8reset::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (数えるだけ)
#[flux_rs::spec(fn(u32, u32, u32, u32) -> Level)]
fn level_of(texture: u32, levels: u32, face: u32, level: u32) -> Level {
    Level { texture, index: host_len(face.saturating_mul(levels).saturating_add(level)) }
}

/// 元の `level` 番目の段から先の段へ、初めの段の範囲 `parts` の分を写す。`spots` は (元、先)。
///
/// # 契約
/// - 拒む: 段が無いか、読み書きできないか、範囲が先の段に収まらなければ `api` の `End`
/// - 後: 範囲の画素を写した @test(sake::guests d3d8lock::the_default_host_matches_windows) @test(sake::guests d3d8reset::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, (Level, Level), u32, &[Area]) -> Result<(), End>)]
fn update_level(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, spots: (Level, Level), level: u32, parts: &[Area]) -> Result<(), End> {
    let (source, target) = (Spot::Level(spots.0), Spot::Level(spots.1));
    let shapes = (source.look(ctx.dll(), api)?.0.shape, target.look(ctx.dll(), api)?.0.shape);
    let pixels = load(ctx, api, source)?;
    let mut copied = load(ctx, api, target)?;
    for part in parts {
        let part = level_part(*part, level, shapes.0).ok_or(state("書き換えた所の段の範囲"))?;
        copy_area(&pixels, &mut copied, shapes, part).ok_or(state("書き換えた所の写し"))?;
    }
    store(ctx, api, target, copied)
}
