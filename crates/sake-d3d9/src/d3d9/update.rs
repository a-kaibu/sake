//! テクスチャの書き換えた所の記録と、IDirect3DDevice9::UpdateTexture と、MANAGED のテクスチャの装置の写し。
//!
//! 実機 (guest/d3d9tex.golden): 作ったばかりのテクスチャは全体が書き換えた所。書くための Lock はその矩形を、GetDC は全体を、
//! AddDirtyRect は渡した矩形を足す。矩形は六つまで別々に覚え、七つ目 (同じ矩形でも数える)
//! からは全体を書き換えた所にする。UpdateTexture は書き換えた所だけを写し、写した先によらず
//! 記録を空にする。
//!
//! 実機 (guest/d3d9cube.golden): 記録は立方体の面ごとで、一番大きい段だけのもの。書き換えた面の全ての段を写し、書き換えた所が無ければ、
//! 形の違うテクスチャの組でも何も写さず D3D_OK。
//!
//! 実機 (guest/d3d9pal.golden): MANAGED のテクスチャは、描くときに書き換えた所だけを装置の写しへ移す。

use sake::win::args::ComObject;
use std::rc::Rc;

use sake_d3d9_core::d3d9::bits::lockable;
use super::copy::{Source, Guests, copy_part};
use super::image::{Extent, Image, POOL_DEFAULT, POOL_SYSTEMMEM, Shape, Spot};
use super::texture::{Form, Place};
use super::volume;
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use sake_raster::geom::Rect;
use sake::win::state;

/// 場所 `place` (一番大きい段) の、番地 `rect` の矩形を汚す。AddDirtyRect の本体。
///
/// # 契約
/// - 拒む: テクスチャでないか、読めない矩形なら `api` の `End`
/// - 後: NULL なら全体、面に収まる空でない矩形ならその矩形が書き換えた所に加わって D3D_OK、他の矩形と無い面は INVALIDCALL で何も変わらない @test(sake::guests d3d9tex::the_default_host_matches_windows) @test(sake::guests d3d9cube::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。テクスチャは変えない
///
/// 篩型で絞らない: 番地と番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Place, Va) -> Result<Reply, End>)]
pub(super) fn soil_rect(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, place: Place, rect: Va) -> Result<Reply, End> {
    let Some(shape) = ctx.dll().texture(api, this)?.image(place).map(|image| image.shape) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    let part = if rect.get() == 0 {
        shape.bounds()
    } else {
        let given: Rect<i32> = abi::read_value(ctx.process(), ctx.env(), rect).or_unsupported(api, D3d9Case::UnreadableArgs)?;
        let Some(part) = lockable(&given, shape.width, shape.height) else {
            return Ok(Reply::Return(INVALIDCALL));
        };
        // DXT の矩形は、四つの端がどれも塊の境 (guest/d3d9format.golden)。
        let (side, _) = shape.cell();
        if [part.left, part.top, part.right, part.bottom].iter().any(|edge| !edge.is_multiple_of(side)) {
            return Ok(Reply::Return(INVALIDCALL));
        }
        part
    };
    ctx.dll_mut().texture_mut(api, this)?.soil(place.face, part).ok_or(state("段の無いテクスチャ"))?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DTexture9::AddDirtyRect。
///
/// # 契約
/// - 拒む: テクスチャでないか、読めない矩形なら `End`
/// - 後: [`soil_rect`] @test(sake::guests d3d9tex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。テクスチャは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn add_dirty_rect(ctx: &mut Ctx<'_, '_, D3d9>, (this, rect): (ComObject, Va)) -> Result<Reply, End> {
    soil_rect(ctx, "IDirect3DTexture9::AddDirtyRect", this.0, Place::FIRST, rect)
}

/// IDirect3DDevice9::UpdateTexture — SYSTEMMEM のテクスチャの書き換えた所を DEFAULT のテクスチャへ写す。
///
/// # 契約
/// - 拒む: 装置でない、テクスチャでない、読めない画素なら `End`。書き換えた所が在って、形か段の数か大きさか形式の違う組、段が幾つもあるときの一部だけの矩形、Lock か GetDC をしている組なら `End`
/// - 後: 元が SYSTEMMEM で先が DEFAULT なら、書き換えた面の全ての段の、書き換えた所の画素を写して記録を空にし D3D_OK。他の置き場所なら INVALIDCALL で何も変わらない @test(sake::guests d3d9tex::the_default_host_matches_windows) @test(sake::guests d3d9cube::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn update_texture(ctx: &mut Ctx<'_, '_, D3d9>, (this, from, to): (ComObject, ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::UpdateTexture";
    let (source, target) = ctx.dll().copied_textures(API, this.0, (from, to))?;
    let pools = [source, target].map(|texture| texture.image(Place::FIRST).map(|image| image.shape.pool));
    if pools != [Some(POOL_SYSTEMMEM), Some(POOL_DEFAULT)] {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let dirty = source.dirty();
    // 立体は直方体の記録を持つ (volume::update)。
    if source.form != Form::Volume && dirty.is_empty() {
        return Ok(Reply::Return(D3D_OK));
    }
    let shapes = source.shapes();
    // 使い道と置き場所の他は同じ形。
    let sizes = |shapes: &[Shape]| shapes.iter().map(|shape| Shape { usage: 0, pool: POOL_DEFAULT, ..*shape }).collect::<Vec<_>>();
    if source.form == Form::Volume && target.form == Form::Volume {
        if sizes(&shapes) != sizes(&target.shapes()) {
            return Err(unsupported(API, D3d9Case::UpdateShape));
        }
        if !source.images().into_iter().chain(target.images()).all(Image::idle) {
            return Err(unsupported(API, D3d9Case::CopyHeld));
        }
        volume::update(ctx, API, (from.0, to.0), &shapes)?;
        return Ok(Reply::Return(D3D_OK));
    }
    let whole = shapes.first().map(|shape| shape.bounds());
    let parted = shapes.len() > 1 && dirty.iter().any(|(_, part)| Some(*part) != whole);
    if source.form != target.form || sizes(&shapes) != sizes(&target.shapes()) || parted {
        return Err(unsupported(API, D3d9Case::UpdateShape));
    }
    if !source.images().into_iter().chain(target.images()).all(Image::idle) {
        return Err(unsupported(API, D3d9Case::CopyHeld));
    }
    for (face, part) in ctx.dll_mut().texture_mut(API, from.0)?.take_dirty() {
        for (shape, level) in shapes.iter().zip(0..) {
            let place = Place { face, level };
            let base = Spot::Level(from.0, place).image(ctx.dll(), API)?.memory().ok_or(state("SYSTEMMEM のテクスチャの画素がゲストのメモリに無い"))?;
            let part = if level == 0 { part } else { shape.bounds() };
            copy_part(ctx, API, Source { shape: *shape, base, part }, Spot::Level(to.0, place), [part.left, part.top])?;
        }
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
    let parts = texture.take_dirty();
    if parts.is_empty() {
        return Ok(());
    }
    let level = texture.image(Place::FIRST).ok_or(state("段の無いテクスチャ"))?;
    let (shape, base) = (level.shape, level.memory().ok_or(state("MANAGED のテクスチャの画素がゲストのメモリに無い"))?);
    // 溜めた描く命令が前の写しを持っていれば、その写しは残して新しい写しに書く。
    let shown = Rc::make_mut(&mut texture.shown);
    let Some(format) = shape.converted() else {
        shown.resize(host_len(shape.bytes()?), 0);
        for (_, part) in parts {
            let strip = Guests::of(Source { shape, base, part }, shape, [part.left, part.top])?;
            strip.read(process, env, api, shown)?;
        }
        return Ok(());
    };
    // 写しは 32 ビットの色にしたもの。
    shown.resize(host_len(shape.width.checked_mul(shape.height).and_then(|pixels| pixels.checked_mul(4)).ok_or(state("写しのバイト数"))?), 0);
    let mut raw = vec![0; host_len(shape.bytes()?)];
    for (_, part) in parts {
        let strip = Guests::of(Source { shape, base, part }, shape, [part.left, part.top])?;
        strip.read(process, env, api, &mut raw)?;
        shape.unpack(format, &raw, part, shown)?;
    }
    Ok(())
}
