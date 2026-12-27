//! UpdateTexture: SYSTEMMEM のテクスチャの書き換えた所を DEFAULT のテクスチャへ写す。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden・d3d8reset.golden): 写すのは初めの段の書き換えた範囲だけで、細かくない段は範囲の座標を
//! 段の数だけ半分にした (手前の端は切り捨て、奥の端は切り上げ) 所。立方体は面ごとに覚える。元の段が先の段より多ければ、多い分だけ細かい
//! 段を飛ばす。写した後は書き換えた所が無くなる。

use sake::win::args::ComObject;
use super::image::{Area, POOL_DEFAULT, POOL_SYSTEMMEM, Spot, load, store};
use super::object::Level;
use super::texture::Texture;
use sake_d3d9_core::d3d8::update::{Chain, Read, Update, Written, copy_area, level_part};
use super::{D3D_OK, D3d8, INVALIDCALL};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;
use sake_d3d9_core::common::Dirty;
use sake::win::state;

/// D3DFMT_A8R8G8B8。
const A8R8G8B8: u32 = 21;
/// D3DFMT_X8R8G8B8。
const X8R8G8B8: u32 = 22;

/// テクスチャの段の並び。
///
/// # 契約
/// - 後: 種類と段の数と、段の形 @test(sake::guests d3d8reset::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
fn chain(texture: &Texture) -> Chain {
    Chain { layout: texture.layout, levels: texture.levels, shapes: texture.images.iter().map(|image| image.shape).collect() }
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
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn update_texture(ctx: &mut Ctx<'_, '_, D3d8>, (this, source, target): (ComObject, ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::UpdateTexture";
    ctx.dll().device(API, this.0)?;
    let (from, into) = (ctx.dll().texture(API, source.0)?, ctx.dll().texture(API, target.0)?);
    let (first, second) = (from.first().ok_or(state("段の無いテクスチャ"))?, into.first().ok_or(state("段の無いテクスチャ"))?);
    if (first.pool, second.pool) != (POOL_SYSTEMMEM, POOL_DEFAULT) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let unmeasured = unsupported(API, D3d8Case::UpdateShape);
    if first.format != second.format && (first.format, second.format) != (A8R8G8B8, X8R8G8B8) {
        return Err(unmeasured);
    }
    let faces: Vec<Vec<Area>> = ctx.dll_mut().texture_mut(API, source.0)?.dirty.iter_mut().map(Dirty::take).collect();
    if faces.iter().all(Vec::is_empty) {
        return Ok(Reply::Return(D3D_OK));
    }
    let (from, into) = (ctx.dll().texture(API, source.0)?, ctx.dll().texture(API, target.0)?);
    let update = Update { source: chain(from), target: chain(into) };
    let skip = update.skipped().ok_or(unmeasured)?;
    if from.images.iter().chain(&into.images).any(|image| image.locked) {
        return Err(unsupported(API, D3d8Case::CopyHeld));
    }
    for (face, parts) in (0..).zip(&faces) {
        for pair in update.pairs(skip, face) {
            let spots = (Level { texture: source.0, index: pair.from }, Level { texture: target.0, index: pair.into });
            update_level(ctx, API, spots, pair.level, parts)?;
        }
    }
    Ok(Reply::Return(D3D_OK))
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
        copy_area(Read { pixels: &pixels, shape: shapes.0 }, Written { pixels: &mut copied, shape: shapes.1 }, part).ok_or(state("書き換えた所の写し"))?;
    }
    store(ctx, api, target, copied)
}
