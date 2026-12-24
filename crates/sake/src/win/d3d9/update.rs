//! テクスチャの書き換えた所の記録と、IDirect3DDevice9::UpdateTexture と、MANAGED のテクスチャの装置の写し。
//!
//! 実機 (guest/d3d9tex.golden): 作ったばかりのテクスチャは全体が書き換えた所。書くための Lock はその矩形を、GetDC は全体を、
//! AddDirtyRect は渡した矩形を足す。矩形は六つまで別々に覚え、七つ目 (同じ矩形でも数える)
//! からは全体を書き換えた所にする。UpdateTexture は書き換えた所だけを写し、写した先によらず
//! 記録を空にする。
//!
//! 実機 (guest/d3d9pal.golden): MANAGED のテクスチャは、描くときに書き換えた所だけを装置の写しへ移す。

use crate::win::args::ComObject;
use std::rc::Rc;

use super::bits::lockable;
use super::copy::{Source, Strip, copy_part};
use super::image::{POOL_DEFAULT, POOL_SYSTEMMEM, Shape, Spot};
use super::{D3D_OK, D3d9, INVALIDCALL};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;
use crate::win::geom::Rect;
use crate::win::state;

/// IDirect3DTexture9::AddDirtyRect。
///
/// # 契約
/// - 拒む: テクスチャでないか、読めない矩形なら `End`
/// - 後: NULL なら全体、面に収まる空でない矩形ならその矩形が書き換えた所に加わって D3D_OK、他の矩形は INVALIDCALL で何も変わらない @test(sake::guests d3d9tex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。テクスチャは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn add_dirty_rect(ctx: &mut Ctx<'_, '_, D3d9>, (this, rect): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DTexture9::AddDirtyRect";
    let shape = ctx.dll().texture(API, this.0)?.image(0).ok_or(state("段の無いテクスチャ"))?.shape;
    let part = if rect.get() == 0 {
        shape.bounds()
    } else {
        let given: Rect<i32> = abi::read_value(ctx.process(), ctx.env(), rect).or_unsupported(API, D3d9Case::UnreadableArgs)?;
        let Some(part) = lockable(&given, shape.width, shape.height) else {
            return Ok(Reply::Return(INVALIDCALL));
        };
        part
    };
    ctx.dll_mut().texture_mut(API, this.0)?.dirty.add(shape.bounds(), part);
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::UpdateTexture — SYSTEMMEM のテクスチャの書き換えた所を DEFAULT のテクスチャへ写す。
///
/// # 契約
/// - 拒む: 装置でない、テクスチャでない、段が一つでないか大きさか形式の違う組、Lock か GetDC をしている組、読めない画素なら `End`
/// - 後: 元が SYSTEMMEM で先が DEFAULT なら、書き換えた所の画素を写して記録を空にし D3D_OK。他の置き場所なら INVALIDCALL で何も変わらない @test(sake::guests d3d9tex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を写す途中で止まる
/// - 順序: 全て写してから記録を空にする
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn update_texture(ctx: &mut Ctx<'_, '_, D3d9>, (this, from, to): (ComObject, ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::UpdateTexture";
    let (source, target) = ctx.dll().copied_textures(API, this.0, (from, to))?;
    let pools = (source.image(0).map(|image| image.shape.pool), target.image(0).map(|image| image.shape.pool));
    if pools != (Some(POOL_SYSTEMMEM), Some(POOL_DEFAULT)) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let (Some(source), Some(target)) = (source.only_level(), target.only_level()) else {
        return Err(unsupported(API, D3d9Case::UpdateShape));
    };
    let shape = source.shape;
    if target.shape != (Shape { usage: target.shape.usage, pool: POOL_DEFAULT, ..shape }) {
        return Err(unsupported(API, D3d9Case::UpdateShape));
    }
    if !source.idle() || !target.idle() {
        return Err(unsupported(API, D3d9Case::CopyHeld));
    }
    let base = source.memory().ok_or(state("SYSTEMMEM のテクスチャの画素がゲストのメモリに無い"))?;
    let dirty = ctx.dll_mut().texture_mut(API, from.0)?.dirty.take();
    for part in dirty {
        copy_part(ctx, API, Source { shape, base, part }, Spot::Level(to.0, 0), [part.left, part.top])?;
    }
    Ok(Reply::Return(D3D_OK))
}

/// MANAGED のテクスチャ `this` の装置の写しを、書き換えた所だけゲストのメモリの画素に合わせる。
///
/// # 契約
/// - 拒む: テクスチャでないか、画素がゲストのメモリに無いか、読めない画素なら `End`
/// - 後: 写しは一番大きい段の画素で、書き換えた所の記録は空 @test(sake::guests d3d9pal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を写す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32) -> Result<(), End>)]
pub(super) fn refresh(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32) -> Result<(), End> {
    let process = ctx.process();
    let (d3d, _, env) = ctx.parts();
    let texture = d3d.texture_mut(api, this)?;
    let parts = texture.dirty.take();
    if parts.is_empty() {
        return Ok(());
    }
    let level = texture.image(0).ok_or(state("段の無いテクスチャ"))?;
    let (shape, base) = (level.shape, level.memory().ok_or(state("MANAGED のテクスチャの画素がゲストのメモリに無い"))?);
    // 溜めた描く命令が前の写しを持っていれば、その写しは残して新しい写しに書く。
    let shown = Rc::make_mut(&mut texture.shown);
    shown.resize(host_len(shape.bytes()?), 0);
    for part in parts {
        let strip = Strip::of(Source { shape, base, part }, shape, [part.left, part.top])?;
        strip.read(process, env, api, shown)?;
    }
    Ok(())
}
