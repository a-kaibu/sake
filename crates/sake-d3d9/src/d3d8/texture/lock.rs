//! テクスチャの段の Lock と、汚した範囲と、詳しさの段 (LOD)。

use super::*;

/// IDirect3DTexture8::LockRect — 立体の LockBox も同じ。
///
/// # 契約
/// - 拒む: テクスチャでない、無い段 (実機は落ちる)、読めない引数、書けない出力先なら `End`
/// - 後: [`lock_spot`] の答え @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, Va, Va, Flags)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn lock_texture(ctx: &mut Ctx<'_, '_, D3d8>, (this, level, out, part, flags): (ComObject, Index, Va, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DTexture8::LockRect";
    let level = flat_level(ctx.dll(), API, this.0, level.0)?;
    Ok(Reply::Return(lock_spot(ctx, API, Lock { spot: Spot::Level(level), out: out.get(), part: part.get(), flags: flags.0 })?))
}

/// IDirect3DTexture8::UnlockRect — 立体の UnlockBox も同じ。
///
/// # 契約
/// - 拒む: テクスチャでないか、無い段なら `End`
/// - 後: [`unlock_spot`] の答え @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn unlock_texture(ctx: &mut Ctx<'_, '_, D3d8>, (this, level): (ComObject, Index)) -> Result<Reply, End> {
    const API: &str = "IDirect3DTexture8::UnlockRect";
    let level = flat_level(ctx.dll(), API, this.0, level.0)?;
    Ok(Reply::Return(unlock_spot(ctx.dll_mut(), API, Spot::Level(level))?))
}

/// 平らか立体のテクスチャ `this` の `level` 番目の段。
///
/// # 契約
/// - 拒む: テクスチャでないか、無い段 (実機は落ちる) なら `api` の `End`
/// - 後: 段の場所 @test(sake::guests d3d8lock::the_default_host_matches_windows)
fn flat_level(d3d: &D3d8, api: &'static str, this: u32, level: u32) -> Result<Level, End> {
    let index = d3d.texture(api, this)?.mips().index(Subresource { face: 0, level }).ok_or(unsupported(api, D3d8Case::LevelIndex))?;
    Ok(Level { texture: this, index })
}

/// 立方体のテクスチャ `this` の、面 `face` の `level` 番目の段。
///
/// # 契約
/// - 拒む: テクスチャでないか、無い段 (実機は落ちる) なら `api` の `End`
/// - 後: 段の場所。無い面なら `None` @test(sake::guests d3d8lock::the_default_host_matches_windows)
fn face_level(d3d: &D3d8, api: &'static str, this: u32, face: u32, level: u32) -> Result<Option<Spot>, End> {
    let texture = d3d.texture(api, this)?;
    if face >= Layout::Cube.faces() {
        return Ok(None);
    }
    let index = texture.mips().index(Subresource { face, level }).ok_or(unsupported(api, D3d8Case::LevelIndex))?;
    Ok(Some(Spot::Level(Level { texture: this, index })))
}

/// IDirect3DCubeTexture8::LockRect。
///
/// # 契約
/// - 拒む: テクスチャでない、無い段、読めない引数、書けない出力先なら `End`
/// - 後: [`lock_spot`] の答え。無い面は何も書かず INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ValueType, Index, Va, Va, Flags)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn lock_cube(ctx: &mut Ctx<'_, '_, D3d8>, (this, face, level, out, part, flags): (ComObject, ValueType, Index, Va, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DCubeTexture8::LockRect";
    let Some(spot) = face_level(ctx.dll(), API, this.0, face.0, level.0)? else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    Ok(Reply::Return(lock_spot(ctx, API, Lock { spot, out: out.get(), part: part.get(), flags: flags.0 })?))
}

/// IDirect3DCubeTexture8::UnlockRect。
///
/// # 契約
/// - 拒む: テクスチャでないか、無い段なら `End`
/// - 後: [`unlock_spot`] の答え。無い面は INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ValueType, Index)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn unlock_cube(ctx: &mut Ctx<'_, '_, D3d8>, (this, face, level): (ComObject, ValueType, Index)) -> Result<Reply, End> {
    const API: &str = "IDirect3DCubeTexture8::UnlockRect";
    let Some(spot) = face_level(ctx.dll(), API, this.0, face.0, level.0)? else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    Ok(Reply::Return(unlock_spot(ctx.dll_mut(), API, spot)?))
}

/// テクスチャ `this` の面 `face` の初めの段の `part` (RECT か D3DBOX、0 なら全体) を書き換えた所に足す。
///
/// # 契約
/// - 拒む: テクスチャでないか、読めなければ `api` の `End`
/// - 後: 段の中の範囲なら足して D3D_OK。外へ出る範囲は INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — テクスチャを引けずに止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, u32, u32) -> Result<Reply, End>)]
fn add_dirty(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, face: u32, part: u32) -> Result<Reply, End> {
    let texture = ctx.dll().texture(api, this)?;
    let index = texture.mips().index(Subresource { face, level: 0 }).ok_or(unsupported(api, D3d8Case::LevelIndex))?;
    let (shape, volume) = (texture.first().ok_or(state("段の無いテクスチャ"))?, texture.layout == Layout::Volume);
    let span = read_span(ctx, api, part, shape, volume)?;
    if part != 0 && !span.fits(shape) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let texture = ctx.dll_mut().texture_mut(api, this)?;
    texture.touch(index, &span);
    if let Some(image) = texture.images.get_mut(index) {
        image.seen = None;
    }
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DTexture8::AddDirtyRect — 立体の AddDirtyBox も同じ。
///
/// # 契約
/// - 拒む: テクスチャでないか、読めない引数なら `End`
/// - 後: 範囲を書き換えた所に足して D3D_OK。外へ出る範囲は INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn add_dirty_rect(ctx: &mut Ctx<'_, '_, D3d8>, (this, part): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DTexture8::AddDirtyRect";
    add_dirty(ctx, API, this.0, 0, part.get())
}

/// IDirect3DCubeTexture8::AddDirtyRect。
///
/// # 契約
/// - 拒む: テクスチャでないか、読めない引数なら `End`
/// - 後: 範囲を足して D3D_OK。無い面か外へ出る範囲は INVALIDCALL @test(sake::guests d3d8lock::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ValueType, Va)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn add_dirty_cube(ctx: &mut Ctx<'_, '_, D3d8>, (this, face, part): (ComObject, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DCubeTexture8::AddDirtyRect";
    ctx.dll().texture(API, this.0)?;
    if face.0 >= Layout::Cube.faces() {
        return Ok(Reply::Return(INVALIDCALL));
    }
    add_dirty(ctx, API, this.0, face.0, part.get())
}

/// IDirect3DBaseTexture8::SetLOD。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 前の番号。MANAGED なら番号 (終わりの段まで) を据え、他はいつも 0 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Number)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn set_lod(ctx: &mut Ctx<'_, '_, D3d8>, (this, lod): (ComObject, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DBaseTexture8::SetLOD";
    let texture = ctx.dll_mut().texture_mut(API, this.0)?;
    let managed = texture.first().is_some_and(|shape| shape.pool == POOL_MANAGED);
    let last = texture.levels.saturating_sub(1);
    Ok(Reply::Return(if managed { std::mem::replace(&mut texture.lod, lod.0.min(last)) } else { 0 }))
}

/// IDirect3DBaseTexture8::GetLOD。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 据えた番号 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn get_lod(ctx: &mut Ctx<'_, '_, D3d8>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DBaseTexture8::GetLOD";
    Ok(Reply::Return(ctx.dll().texture(API, this.0)?.lod))
}
