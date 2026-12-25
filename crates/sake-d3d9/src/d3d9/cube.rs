//! IDirect3DCubeTexture9 の、面の番号を取る方法。中身と規則は [`super::texture`]。

use super::D3d9;
use super::texture::{Place, give_level, lock_level, unlock_level};
use super::update::soil_rect;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, Flags, Index, ValueType};
use sake::win::ctx::Ctx;

/// IDirect3DCubeTexture9::GetCubeMapSurface。
///
/// # 契約
/// - 拒む: テクスチャでないか、尽きた資源なら `End`
/// - 後: 面 `face` の段 `level` の [`give_level`] @test(sake::guests d3d9cube::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ValueType, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_cube_map_surface(ctx: &mut Ctx<'_, '_, D3d9>, (this, face, level, out): (ComObject, ValueType, Index, Va)) -> Result<Reply, End> {
    give_level(ctx, "IDirect3DCubeTexture9::GetCubeMapSurface", this.0, Place::of(face.0, level.0), out.get())
}

/// IDirect3DCubeTexture9::LockRect。
///
/// # 契約
/// - 拒む: テクスチャでないか、[`super::image::lock_image`] が拒めば `End`
/// - 後: 面 `face` の段 `level` の [`lock_level`] @test(sake::guests d3d9cube::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ValueType, Index, Va, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn lock_cube(ctx: &mut Ctx<'_, '_, D3d9>, (this, face, level, out, rect, flags): (ComObject, ValueType, Index, Va, Va, Flags)) -> Result<Reply, End> {
    lock_level(ctx, "IDirect3DCubeTexture9::LockRect", this.0, Place::of(face.0, level.0), (out.get(), rect.get(), flags.0))
}

/// IDirect3DCubeTexture9::UnlockRect。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 面 `face` の段 `level` の [`unlock_level`] @test(sake::guests d3d9cube::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ValueType, Index)) -> Result<Reply, End>)]
pub(super) fn unlock_cube(ctx: &mut Ctx<'_, '_, D3d9>, (this, face, level): (ComObject, ValueType, Index)) -> Result<Reply, End> {
    unlock_level(ctx, "IDirect3DCubeTexture9::UnlockRect", this.0, Place::of(face.0, level.0))
}

/// IDirect3DCubeTexture9::AddDirtyRect。
///
/// # 契約
/// - 拒む: テクスチャでないか、読めない矩形なら `End`
/// - 後: 面 `face` の [`soil_rect`] @test(sake::guests d3d9cube::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。テクスチャは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ValueType, Va)) -> Result<Reply, End>)]
pub(super) fn add_dirty_cube_rect(ctx: &mut Ctx<'_, '_, D3d9>, (this, face, rect): (ComObject, ValueType, Va)) -> Result<Reply, End> {
    soil_rect(ctx, "IDirect3DCubeTexture9::AddDirtyRect", this.0, Place::of(face.0, 0), rect)
}
