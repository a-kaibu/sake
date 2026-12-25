//! IDirect3DVolumeTexture9 と IDirect3DVolume9: 作ること、箱の Lock、書き換えた所と UpdateTexture。
//!
//! 実機 (guest/d3d9volume.golden): 使い道は無しと動的だけで、形式 0 と深度の形式は作れない。段は幅・高さ・奥行きのどれも半分にし、
//! 一番長い辺が 1 になるまで並べる。DXT は幅と高さが 4 の倍数で、奥行きはいくつでもよい。Lock は D3DLOCKED_BOX (行の幅、一枚の
//! バイト数、左上手前の画素の番地) を書く。動的でない DEFAULT の段は三つの 0 を書いて D3DERR_INVALIDCALL。Lock していない段の
//! UnlockBox も D3DERR_INVALIDCALL。書き換えた所は一番大きい段の直方体を面の矩形と同じ数え方で覚え、UpdateTexture は下の段に
//! 縮めて写す。

use sake::win::args::{ComObject, D3dFormat, D3dPool, Flags, Index, Number};

use sake_d3d9_core::d3d9::surface::{Cuboid, Shape};
use super::image::{Extent, LOCK_NO_DIRTY_UPDATE, LOCK_READONLY, POOL_DEFAULT, known_lock, put_or_raise};
use super::object::{Kind, VolumeLevel};
use super::resource::identify;
use super::texture::{Form, Place, Request, USAGE_DYNAMIC, create, give_level};
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use sake::win::state;

/// IDirect3DDevice9::CreateVolumeTexture。
///
/// # 契約
/// - 拒む: 装置でない、共有のハンドル、測っていない使い道か形式、書けない出力先、尽きた資源なら `End`
/// - 後: 拒む引数なら INVALIDCALL と NULL、他は参照 1 の新しい立体のテクスチャ @test(sake::guests d3d9volume::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Number, Number, Number, Number, Flags, D3dFormat, D3dPool, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_volume_texture(ctx: &mut Ctx<'_, '_, D3d9>, (this, width, height, depth, levels, usage, format, pool, out, shared): (ComObject, Number, Number, Number, Number, Flags, D3dFormat, D3dPool, Va, Va)) -> Result<Reply, End> {
    let shape = Shape { format: format.0, usage: usage.0, pool: pool.0, width: width.0, height: height.0, depth: depth.0 };
    create(ctx, "IDirect3DDevice9::CreateVolumeTexture", this.0, Request { form: Form::Volume, shape, levels: levels.0 }, [out.get(), shared.get()])
}

/// IDirect3DVolumeTexture9::GetVolumeLevel。
///
/// # 契約
/// - 拒む: テクスチャでないか、尽きた資源なら `End`
/// - 後: 段 `level` の [`give_level`] @test(sake::guests d3d9volume::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 段のオブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_volume_level(ctx: &mut Ctx<'_, '_, D3d9>, (this, level, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    give_level(ctx, "IDirect3DVolumeTexture9::GetVolumeLevel", this.0, Place::of(0, level.0), out.get())
}

/// 立体の段のオブジェクト `this` の指す段。
///
/// # 契約
/// - 拒む: IDirect3DVolume9 でなければ `End`
/// - 後: テクスチャと段の番号 @test(sake::guests d3d9volume::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn volume_of(d3d: &D3d9, api: &'static str, this: u32) -> Result<VolumeLevel, End> {
    let Kind::Volume(volume) = d3d.kind(api, this)? else {
        return Err(unsupported(api, D3d9Case::NotTexture));
    };
    Ok(*volume)
}

/// テクスチャ `texture` の段 `level` を Lock し、D3DLOCKED_BOX を `out` に書く。
///
/// # 契約
/// - 拒む: テクスチャでないか、測っていない旗か、読めない直方体なら `api` の `End`
/// - 後: 段が無いか Lock していれば INVALIDCALL で何も書かない。動的でない DEFAULT の段か、段の外か塊の境でない直方体なら三つの 0 を書いて INVALIDCALL。他は行の幅・一枚のバイト数・直方体の角の番地を書き、段は Lock され、一番大きい段なら READONLY も NO_DIRTY_UPDATE も無ければ直方体が汚れる @test(sake::guests d3d9volume::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `out` に書く途中で止まる
/// - 順序: `out` に書いてから Lock した印を付ける
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, usize, (u32, u32, u32)) -> Result<Reply, End>)]
fn lock_box(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, texture: u32, level: usize, (out, part, flags): (u32, u32, u32)) -> Result<Reply, End> {
    let place = Place { face: 0, level };
    let Some(image) = ctx.dll().texture(api, texture)?.image(place) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    if !image.idle() {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let (shape, base) = (image.shape, image.memory().ok_or(state("立体の段の画素がゲストのメモリに無い"))?);
    let refused = |ctx: &mut Ctx<'_, '_, D3d9>| Ok(put_or_raise(ctx, out, &[0, 0, 0])?.err().unwrap_or(Reply::Return(INVALIDCALL)));
    if shape.pool == POOL_DEFAULT && shape.usage & USAGE_DYNAMIC == 0 {
        return refused(ctx);
    }
    known_lock(api, flags)?;
    let chosen = if part == 0 {
        shape.whole()
    } else {
        let words: [u32; 6] = abi::read_value(ctx.process(), ctx.env(), Va::new(part)).or_unsupported(api, D3d9Case::UnreadableArgs)?;
        let Some(chosen) = Cuboid::of(words, shape) else {
            return refused(ctx);
        };
        chosen
    };
    let (pitch, slice) = (shape.pitch()?, shape.slice_bytes().ok_or(state("立体の一枚のバイト数"))?);
    let corner = chosen.front.checked_mul(slice).zip(shape.offset(chosen.area, pitch)).and_then(|(slices, rows)| slices.checked_add(rows));
    let bits = corner.and_then(|corner| base.get().checked_add(corner)).ok_or(state("Lock の角の番地"))?;
    if let Err(raised) = put_or_raise(ctx, out, &[pitch, slice, bits])? {
        return Ok(raised);
    }
    let kept = ctx.dll_mut().texture_mut(api, texture)?;
    kept.image_mut(place).ok_or(state("Lock する立体の段が無い"))?.hold_locked();
    if level == 0 && flags & (LOCK_READONLY | LOCK_NO_DIRTY_UPDATE) == 0 {
        kept.soil_box(chosen).ok_or(state("段の無いテクスチャ"))?;
    }
    Ok(Reply::Return(D3D_OK))
}

/// テクスチャ `texture` の段 `level` の Lock を解く。
///
/// # 契約
/// - 拒む: テクスチャでなければ `api` の `End`
/// - 後: 段が Lock していれば解いて D3D_OK、他は INVALIDCALL で何も変わらない @test(sake::guests d3d9volume::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d9, &str, u32, usize) -> Result<Reply, End>)]
fn unlock_box(d3d: &mut D3d9, api: &'static str, texture: u32, level: usize) -> Result<Reply, End> {
    let released = d3d.texture_mut(api, texture)?.image_mut(Place { face: 0, level }).is_some_and(super::image::Image::release_lock);
    Ok(Reply::Return(if released { D3D_OK } else { INVALIDCALL }))
}

/// IDirect3DVolumeTexture9::LockBox。
///
/// # 契約
/// - 拒む: [`lock_box`] が拒めば `End`
/// - 後: 段 `level` の [`lock_box`] @test(sake::guests d3d9volume::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn lock_texture_box(ctx: &mut Ctx<'_, '_, D3d9>, (this, level, out, part, flags): (ComObject, Index, Va, Va, Flags)) -> Result<Reply, End> {
    lock_box(ctx, "IDirect3DVolumeTexture9::LockBox", this.0, host_len(level.0), (out.get(), part.get(), flags.0))
}

/// IDirect3DVolumeTexture9::UnlockBox。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 段 `level` の [`unlock_box`] @test(sake::guests d3d9volume::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index)) -> Result<Reply, End>)]
pub(super) fn unlock_texture_box(ctx: &mut Ctx<'_, '_, D3d9>, (this, level): (ComObject, Index)) -> Result<Reply, End> {
    unlock_box(ctx.dll_mut(), "IDirect3DVolumeTexture9::UnlockBox", this.0, host_len(level.0))
}

/// IDirect3DVolume9::LockBox。
///
/// # 契約
/// - 拒む: 立体の段でないか、[`lock_box`] が拒めば `End`
/// - 後: 指す段の [`lock_box`] @test(sake::guests d3d9volume::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn lock_volume(ctx: &mut Ctx<'_, '_, D3d9>, (this, out, part, flags): (ComObject, Va, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVolume9::LockBox";
    let volume = volume_of(ctx.dll(), API, this.0)?;
    lock_box(ctx, API, volume.texture, volume.level, (out.get(), part.get(), flags.0))
}

/// IDirect3DVolume9::UnlockBox。
///
/// # 契約
/// - 拒む: 立体の段でなければ `End`
/// - 後: 指す段の [`unlock_box`] @test(sake::guests d3d9volume::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn unlock_volume(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVolume9::UnlockBox";
    let volume = volume_of(ctx.dll(), API, this.0)?;
    unlock_box(ctx.dll_mut(), API, volume.texture, volume.level)
}

/// IDirect3DVolume9::GetDesc。
///
/// # 契約
/// - 拒む: 立体の段でなければ `End`
/// - 後: 段の D3DVOLUME_DESC を書いて D3D_OK。書けない出力先ならアクセス違反の例外 @test(sake::guests d3d9volume::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_volume_desc(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVolume9::GetDesc";
    let volume = volume_of(ctx.dll(), API, this.0)?;
    let image = ctx.dll().texture(API, volume.texture)?.image(Place { face: 0, level: volume.level });
    let desc = image.ok_or(state("指す立体の段が無い"))?.shape.volume_desc();
    Ok(put_or_raise(ctx, out.get(), &desc)?.err().unwrap_or(Reply::Return(D3D_OK)))
}

/// IDirect3DVolume9::GetContainer。
///
/// # 契約
/// - 拒む: 立体の段でない、読めない番号、書けない出力先なら `End`
/// - 後: テクスチャへの QueryInterface の答え @test(sake::guests d3d9volume::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_volume_container(ctx: &mut Ctx<'_, '_, D3d9>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVolume9::GetContainer";
    let volume = volume_of(ctx.dll(), API, this.0)?;
    identify(ctx, API, volume.texture, iid.get(), out.get())
}

/// IDirect3DVolumeTexture9::AddDirtyBox。
///
/// # 契約
/// - 拒む: テクスチャでないか、読めない直方体なら `End`
/// - 後: NULL なら全体、段に収まる直方体ならそれが書き換えた所に加わって D3D_OK、他は INVALIDCALL で何も変わらない @test(sake::guests d3d9volume::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。テクスチャは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn add_dirty_box(ctx: &mut Ctx<'_, '_, D3d9>, (this, part): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVolumeTexture9::AddDirtyBox";
    let shape = ctx.dll().texture(API, this.0)?.image(Place::FIRST).ok_or(state("段の無いテクスチャ"))?.shape;
    let chosen = if part.get() == 0 {
        shape.whole()
    } else {
        let words: [u32; 6] = abi::read_value(ctx.process(), ctx.env(), part).or_unsupported(API, D3d9Case::UnreadableArgs)?;
        let Some(chosen) = Cuboid::of(words, shape) else {
            return Ok(Reply::Return(INVALIDCALL));
        };
        chosen
    };
    ctx.dll_mut().texture_mut(API, this.0)?.soil_box(chosen).ok_or(state("段の無いテクスチャ"))?;
    Ok(Reply::Return(D3D_OK))
}

/// 段の形 `shape` の画素の先頭 `from` から `to` へ、直方体 `part` の塊の行を写す。
///
/// # 契約
/// - 前: `from` と `to` はこの形の段の画素の先頭 @caller
/// - 拒む: 読めないか書けない画素なら `api` の `End`
/// - 後: 直方体の画素は元の画素で、他は変わらない @test(sake::guests d3d9volume::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を写す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, Shape, Cuboid, (Va, Va)) -> Result<(), End>)]
fn copy_box(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, shape: Shape, part: Cuboid, (from, to): (Va, Va)) -> Result<(), End> {
    let outside = || state("写す直方体の位置");
    let (pitch, slice) = (shape.pitch()?, shape.slice_bytes().ok_or_else(outside)?);
    let blocks = shape.blocks(part.area);
    let width = part.area.right.checked_sub(part.area.left).ok_or_else(outside)?;
    let line = host_len(shape.line(width)?);
    let start = shape.offset(part.area, pitch).ok_or_else(outside)?;
    for z in part.front..part.back {
        for row in 0..blocks.bottom.saturating_sub(blocks.top) {
            let at = z.checked_mul(slice).zip(row.checked_mul(pitch)).and_then(|(slices, rows)| slices.checked_add(rows)?.checked_add(start)).ok_or_else(outside)?;
            let source = Va::new(from.get().checked_add(at).ok_or_else(outside)?);
            let target = Va::new(to.get().checked_add(at).ok_or_else(outside)?);
            let bytes = abi::read_vec(ctx.process(), ctx.env(), source, line).or_unsupported(api, D3d9Case::UnreadableArgs)?;
            abi::write_bytes(ctx.process(), ctx.env(), target, &bytes).or_unsupported(api, D3d9Case::UnwritableOut)?;
        }
    }
    Ok(())
}

/// 立体のテクスチャの組 `(from, to)` の UpdateTexture。段の形は `shapes`。
///
/// # 契約
/// - 前: 二つは段の形の同じ立体のテクスチャで、どの段も貸していない @caller
/// - 拒む: 画素が読めないか書けなければ `api` の `End`
/// - 後: 元の書き換えた直方体を下の段に縮めた所まで全ての段に写し、記録は空 @test(sake::guests d3d9volume::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を写す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, (u32, u32), &[Shape]) -> Result<(), End>)]
pub(super) fn update(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, (from, to): (u32, u32), shapes: &[Shape]) -> Result<(), End> {
    for part in ctx.dll_mut().texture_mut(api, from)?.take_boxes() {
        for (shape, level) in shapes.iter().zip(0..) {
            let place = Place { face: 0, level: host_len(level) };
            let base = |texture| ctx.dll().texture(api, texture)?.image(place).and_then(super::image::Image::memory).ok_or(state("立体の段の画素がゲストのメモリに無い"));
            let memory = (base(from)?, base(to)?);
            copy_box(ctx, api, *shape, part.lowered(level, *shape), memory)?;
        }
    }
    Ok(())
}
