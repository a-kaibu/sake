//! テクスチャの使う段: SetLOD・GetLOD と、段を自動で作る方法。
//!
//! 実機 (guest/d3d9own.golden): SetLOD は、段を自動で作らない MANAGED のテクスチャだけが覚える。SetAutoGenFilterType は、段を自動で
//! 作らないテクスチャでも点・線形・異方の三つを覚える。

use sake::win::args::{ComObject, Flags, Number};
use super::image::POOL_MANAGED;
use super::texture::USAGE_AUTOGEN;
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::guest::len32;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::state;

/// IDirect3DBaseTexture9::SetLOD。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 前の番号。段を自動で作らない MANAGED のテクスチャは最後の段までに収めた `lod` を覚え、他はいつも 0 @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Number)) -> Result<Reply, End>)]
pub(super) fn set_lod(ctx: &mut Ctx<'_, '_, D3d9>, (this, lod): (ComObject, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DBaseTexture9::SetLOD";
    let shapes = ctx.dll().texture(API, this.0)?.shapes();
    let shape = shapes.first().ok_or(state("段の無いテクスチャ"))?;
    let last = len32(shapes.len()).ok_or(state("テクスチャの段の数"))?.saturating_sub(1);
    let next = if shape.pool == POOL_MANAGED && shape.usage & USAGE_AUTOGEN == 0 { lod.0.min(last) } else { 0 };
    let kept = &mut ctx.dll_mut().texture_mut(API, this.0)?.lod;
    Ok(Reply::Return(std::mem::replace(kept, next)))
}

/// IDirect3DBaseTexture9::GetLOD。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 覚えた、使う一番細かい段の番号 @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_lod(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().texture("IDirect3DBaseTexture9::GetLOD", this.0)?.lod))
}

/// IDirect3DBaseTexture9::SetAutoGenFilterType。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 点 (1)・線形 (2)・異方 (3) なら覚えて D3D_OK、他は何も変えず INVALIDCALL @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Flags)) -> Result<Reply, End>)]
pub(super) fn set_auto_gen_filter_type(ctx: &mut Ctx<'_, '_, D3d9>, (this, filter): (ComObject, Flags)) -> Result<Reply, End> {
    let texture = ctx.dll_mut().texture_mut("IDirect3DBaseTexture9::SetAutoGenFilterType", this.0)?;
    if !matches!(filter.0, 1..=3) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    texture.filter = filter.0;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DBaseTexture9::GetAutoGenFilterType。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 覚えた取り方 (設定していなければ線形の 2) @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_auto_gen_filter_type(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().texture("IDirect3DBaseTexture9::GetAutoGenFilterType", this.0)?.filter))
}

/// IDirect3DBaseTexture9::GenerateMipSubLevels — 自動で作る段は見えず、描くときは一番大きい段だけを使う。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 何も変えず 0 @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn generate_mip_sub_levels(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().texture("IDirect3DBaseTexture9::GenerateMipSubLevels", this.0)?;
    Ok(Reply::Return(0))
}
