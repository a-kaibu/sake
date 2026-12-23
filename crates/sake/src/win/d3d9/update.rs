//! テクスチャの書き換えた所の記録と、IDirect3DDevice9::UpdateTexture と、MANAGED のテクスチャの装置の写し。
//!
//! 実機 (guest/d3d9tex.golden): 作ったばかりのテクスチャは全体が書き換えた所。書くための Lock はその矩形を、GetDC は全体を、
//! AddDirtyRect は渡した矩形を足す。矩形は六つまで別々に覚え、七つ目 (同じ矩形でも数える)
//! からは全体を書き換えた所にする。UpdateTexture は書き換えた所だけを写し、写した先によらず
//! 記録を空にする。
//!
//! 実機 (guest/d3d9pal.golden): MANAGED のテクスチャは、描くときに書き換えた所だけを装置の写しへ移す。

use std::ops::Range;
use std::rc::Rc;

use kome::ProcessId;

use super::bits::lockable;
use super::image::{POOL_DEFAULT, POOL_SYSTEMMEM, Pixels, Shape, corner_offset};
use super::{D3D_OK, D3d9, INVALIDCALL};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;
use crate::win::Env;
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn add_dirty_rect(ctx: &mut Ctx<'_, '_, D3d9>, (this, rect): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DTexture9::AddDirtyRect";
    let shape = ctx.dll().texture(API, this)?.image(0).ok_or(state("段の無いテクスチャ"))?.shape;
    let part = if rect == 0 {
        shape.bounds()
    } else {
        let given: Rect<i32> = abi::read_value(ctx.process(), ctx.env(), Va::new(rect)).or_unsupported(API, D3d9Case::UnreadableArgs)?;
        let Some(part) = lockable(&given, shape.width, shape.height) else {
            return Ok(Reply::Return(INVALIDCALL));
        };
        part
    };
    ctx.dll_mut().texture_mut(API, this)?.dirty.add(shape.bounds(), part);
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn update_texture(ctx: &mut Ctx<'_, '_, D3d9>, (this, from, to): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::UpdateTexture";
    ctx.dll().device(API, this)?;
    let (source, target) = (ctx.dll().texture(API, from)?, ctx.dll().texture(API, to)?);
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
        return Err(unsupported(API, D3d9Case::UpdateHeld));
    }
    let base = source.memory().ok_or(state("SYSTEMMEM のテクスチャの画素がゲストのメモリに無い"))?;
    let dirty = ctx.dll_mut().texture_mut(API, from)?.dirty.take();
    for part in dirty {
        copy_part(ctx, API, shape, base, to, part)?;
    }
    Ok(Reply::Return(D3D_OK))
}

/// 形 `shape` の画素の矩形 `part` を、ゲストのメモリの `base` からテクスチャ `to` の一番大きい段へ写す。
///
/// # 契約
/// - 前: `to` の一番大きい段の大きさは `shape`、`part` はその中 @caller
/// - 拒む: 読めないか書けない画素なら `End`
/// - 後: `to` の `part` の画素は `base` の画素 @test(sake::guests d3d9tex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を写す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, Shape, Va, u32, Rect<u32>) -> Result<(), End>)]
fn copy_part(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, shape: Shape, base: Va, to: u32, part: Rect<u32>) -> Result<(), End> {
    let (rows, line) = lines(shape, part)?;
    let process = ctx.process();
    let (d3d, _, env) = ctx.parts();
    match &mut d3d.texture_mut(api, to)?.image_mut(0).ok_or(state("段の無いテクスチャ"))?.pixels {
        Pixels::Host(drawing) => drawing.write(|pixels| read_part(process, env, api, shape, base, part, pixels)),
        Pixels::Guest(into) => {
            for row in rows {
                let offset = row_offset(shape, part, row)?;
                let bytes = abi::read_vec(process, env, moved(base, offset)?, host_len(line)).or_unsupported(api, D3d9Case::UnreadableArgs)?;
                abi::write_bytes(process, env, moved(*into, offset)?, &bytes).or_unsupported(api, D3d9Case::UnwritableOut)?;
            }
            Ok(())
        }
        Pixels::Depth => Err(state("テクスチャの深度の画素")),
    }
}

/// 形 `shape` の矩形 `part` を続きの帯に分けた、帯の上の行と、帯一つのバイト数。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `End`
/// - 後: 幅いっぱいの矩形なら一つの帯、他は行ごと
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 矩形はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(Shape, Rect<u32>) -> Result<(Range<u32>, u32), End>)]
fn lines(shape: Shape, part: Rect<u32>) -> Result<(Range<u32>, u32), End> {
    let line = Shape { width: part.right.saturating_sub(part.left), height: 1, ..shape }.bytes()?;
    Ok(if line == shape.pitch()? { (part.top..part.top.saturating_add(1), Shape { height: part.bottom.saturating_sub(part.top), ..shape }.bytes()?) } else { (part.top..part.bottom, line) })
}

/// 矩形 `part` の行 `row` の、面の先頭からのバイト数。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `End`
/// - 後: 行の左の画素の位置
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 行はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(Shape, Rect<u32>, u32) -> Result<u32, End>)]
fn row_offset(shape: Shape, part: Rect<u32>, row: u32) -> Result<u32, End> {
    corner_offset(Rect { top: row, ..part }, shape.pitch()?).ok_or(state("写す行の位置"))
}

/// 番地 `base` から `offset` バイト先。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `End`
/// - 後: 二つの和
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(Va, u32) -> Result<Va, End>)]
fn moved(base: Va, offset: u32) -> Result<Va, End> {
    Ok(Va::new(base.get().checked_add(offset).ok_or(state("写す行の番地"))?))
}

/// 形 `shape` の画素の矩形 `part` を、ゲストのメモリの `base` からホストの画素 `pixels` へ写す。
///
/// # 契約
/// - 前: `pixels` は形 `shape` の全ての画素、`part` はその中 @caller
/// - 拒む: 読めない画素なら `End`
/// - 後: `pixels` の `part` の画素は `base` の画素 @test(sake::guests d3d9tex::the_default_host_matches_windows) @test(sake::guests d3d9pal::the_default_host_matches_windows)
/// - 変える: env, pixels
/// - 失敗: 変えうる env, pixels — 行を写す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, &str, Shape, Va, Rect<u32>, &mut [u8]) -> Result<(), End>)]
fn read_part(process: ProcessId, env: &mut Env<'_>, api: &'static str, shape: Shape, base: Va, part: Rect<u32>, pixels: &mut [u8]) -> Result<(), End> {
    let (rows, line) = lines(shape, part)?;
    for row in rows {
        let offset = row_offset(shape, part, row)?;
        let start = host_len(offset);
        let line = pixels.get_mut(start..start.saturating_add(host_len(line))).ok_or(state("写す先の行"))?;
        abi::read_into(process, env, moved(base, offset)?, line).or_unsupported(api, D3d9Case::UnreadableArgs)?;
    }
    Ok(())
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
        read_part(process, env, api, shape, base, part, shown)?;
    }
    Ok(())
}
