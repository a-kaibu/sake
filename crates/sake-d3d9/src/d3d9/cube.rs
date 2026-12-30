//! IDirect3DCubeTexture9 の、面の番号を取る方法。中身と規則は [`super::texture`]。

use super::D3d9;
use super::texture::{Numbers, Place, give_level};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, Index, ValueType};
use sake::win::ctx::Ctx;

/// IDirect3DCubeTexture9::GetCubeMapSurface。
///
/// # 契約
/// - 拒む: テクスチャでないか、尽きた資源なら `End`
/// - 後: 面 `face` の段 `level` の [`give_level`] @test(sake::guests d3d9cube::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 面を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ValueType, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_cube_map_surface(ctx: &mut Ctx<'_, '_, D3d9>, (this, face, level, out): (ComObject, ValueType, Index, Va)) -> Result<Reply, End> {
    give_level(ctx, "IDirect3DCubeTexture9::GetCubeMapSurface", this.0, Place::of(Numbers { face: face.0, level: level.0 }), out.get())
}

