//! UpdateTexture: SYSTEMMEM のテクスチャの書き換えた所を DEFAULT のテクスチャへ写す。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden): 写すのは初めの段の書き換えた矩形だけで、細かくない段は矩形の座標を段の数だけ半分にした
//! (左上は切り捨て、右下は切り上げ) 所。写した後は書き換えた所が無くなる。

use super::image::{POOL_DEFAULT, POOL_SYSTEMMEM, Shape, Spot, copy_rows, load, packing, store};
use super::object::Level;
use super::texture::Layout;
use super::{D3D_OK, D3d8, INVALIDCALL};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d8Case;
use crate::win::ctx::Ctx;
use crate::win::geom::Rect;
use crate::win::state;

/// D3DFMT_A8R8G8B8。
const A8R8G8B8: u32 = 21;
/// D3DFMT_X8R8G8B8。
const X8R8G8B8: u32 = 22;

/// 初めの段の矩形 `part` の、`level` 段の形 `shape` での塊の矩形 (左右はバイト、上下は塊の行)。
///
/// # 契約
/// - 拒む: 並びの無い形式か、収まらなければ `None`
/// - 後: 座標を `level` 回半分にし (左上は切り捨て、右下は切り上げ)、塊の境へ広げた矩形 @test(sake::guests d3d8lock::the_default_host_matches_windows) @kani(d3d8_dirty_levels)
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(Rect<u32>, u32, Shape) -> Option<Rect<u32>>)]
pub(super) fn level_part(part: Rect<u32>, level: u32, shape: Shape) -> Option<Rect<u32>> {
    let packing = packing(shape.format)?;
    let low = |at: u32| Some(at.checked_shr(level)? / packing.side);
    let high = |at: u32, end: u32| Some(at.div_ceil(1u32.checked_shl(level)?).min(end).div_ceil(packing.side));
    Some(Rect {
        left: low(part.left)?.checked_mul(packing.bytes)?,
        top: low(part.top)?,
        right: high(part.right, shape.width)?.checked_mul(packing.bytes)?,
        bottom: high(part.bottom, shape.height)?,
    })
}

/// IDirect3DDevice8::UpdateTexture。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 かテクスチャでない、平らでないテクスチャ、書き換えた所の残る形の違うテクスチャ、測っていない形式の組、Lock している段なら `End`
/// - 後: 書き換えた所を写して D3D_OK。元が SYSTEMMEM でないか、先が DEFAULT でなければ INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中の段まで写して止まる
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
    if (from.layout, into.layout) != (Layout::Flat, Layout::Flat) || (first.format != second.format && (first.format, second.format) != (A8R8G8B8, X8R8G8B8)) {
        return Err(unmeasured);
    }
    let parts = from.dirty.clone().into_parts();
    if parts.is_empty() {
        return Ok(Reply::Return(D3D_OK));
    }
    if (first.width, first.height, from.levels) != (second.width, second.height, into.levels) {
        return Err(unmeasured);
    }
    if from.images.iter().chain(&into.images).any(|image| image.locked) {
        return Err(unsupported(API, D3d8Case::CopyHeld));
    }
    let shapes: Vec<Shape> = from.images.iter().map(|image| image.shape).collect();
    for ((index, shape), level) in shapes.into_iter().enumerate().zip(0..) {
        let (source, target) = (Spot::Level(Level { texture: source, index }), Spot::Level(Level { texture: target, index }));
        let pixels = load(ctx, API, source)?;
        let mut copied = load(ctx, API, target)?;
        let (pitch, _) = shape.rows()?;
        for part in &parts {
            let part = level_part(*part, level, shape).ok_or(state("書き換えた所の段の矩形"))?;
            copy_rows(&pixels, &mut copied, (pitch, pitch), part, (part.left, part.top)).ok_or(state("書き換えた所の写し"))?;
        }
        store(ctx, API, target, copied)?;
    }
    ctx.dll_mut().texture_mut(API, source)?.dirty = crate::win::d3d::Dirty::default();
    Ok(Reply::Return(D3D_OK))
}
