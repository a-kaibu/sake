//! 面に持たせる値 (一意の値・LOD・優先度・私有データ)。

use super::*;

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 一意さの数をひとつ増やして DD_OK @test(sake::guests ddsurfq::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn change_uniqueness_value(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::ChangeUniquenessValue";
    surface_mut(ctx.dll_mut(), API, this.0)?.rewritten();
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 面の一意さの数 (1 から) を書いて DD_OK @test(sake::guests ddsurfq::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_uniqueness_value(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetUniquenessValue";
    let uniqueness = surface(ctx.dll(), API, this.0)?.uniqueness;
    write_out(ctx, API, out.get(), &uniqueness.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// LOD と Priority の共通 — テクスチャでなければ DDERR_INVALIDOBJECT、テクスチャでも実機は E_INVALIDARG。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 実機どおりのエラー @test(sake::guests ddsurfq::the_default_host_matches_windows)
pub(in crate::ddraw) fn lod_or_priority(ctx: &Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<Reply, End> {
    let surface = surface(ctx.dll(), api, this)?;
    // 実機: オフスクリーン面は DDERR_INVALIDOBJECT、システムメモリのテクスチャは E_INVALIDARG (ddsurfq.golden)。
    Ok(Reply::Return(if surface.is(DDSCAPS_TEXTURE) { E_INVALIDARG } else { DDERR_INVALIDOBJECT }))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 実機のエラーどおり @test(sake::guests ddsurfq::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_lod(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _out): (ComObject, Va)) -> Result<Reply, End> {
    lod_or_priority(ctx, "IDirectDrawSurface7::GetLOD", this.0)
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 実機のエラーどおり @test(sake::guests ddsurfq::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Number)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_lod(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _lod): (ComObject, Number)) -> Result<Reply, End> {
    lod_or_priority(ctx, "IDirectDrawSurface7::SetLOD", this.0)
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 実機のエラーどおり @test(sake::guests ddsurfq::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_priority(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _out): (ComObject, Va)) -> Result<Reply, End> {
    lod_or_priority(ctx, "IDirectDrawSurface7::GetPriority", this.0)
}

/// 実機のエラーどおり (オフスクリーンへの set は実機でクラッシュ — 測れないので同じエラーに寄せる)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Number)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_priority(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _priority): (ComObject, Number)) -> Result<Reply, End> {
    lod_or_priority(ctx, "IDirectDrawSurface7::SetPriority", this.0)
}

/// GUID を読む。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<[u8; 16], End>)]
pub(in crate::ddraw) fn read_guid(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, key: u32) -> Result<[u8; 16], End> {
    read_in(ctx, api, key, 16)?.try_into().map_err(|_| sake::win::state("GUID の長さ"))
}

/// # 契約
/// - 拒む: 面でないか、持ち主や中身の寿命を変える旗なら `End`
/// - 後: ユーザーのデータを鍵に貼り付けて DD_OK @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。面は変えない
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_private_data(ctx: &mut Ctx<'_, '_, Ddraw>, (this, key, data, size, flags): (ComObject, Va, Va, DataLength, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetPrivateData";
    surface(ctx.dll(), API, this.0)?;
    if flags.0 != 0 {
        return Err(unsupported(API, DdrawCase::OtherFlags));
    }
    let key_bytes = read_guid(ctx, API, key.get())?;
    let bytes = read_in(ctx, API, data.get(), size.0)?;
    surface_mut(ctx.dll_mut(), API, this.0)?.private_data.insert(key_bytes, bytes);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 鍵のデータと大きさを写して DD_OK。無ければ DDERR_NOTFOUND、渡された大きさが足りなければ要る大きさだけを書いて DDERR_MOREDATA @test(sake::guests ddsurfq::the_default_host_matches_windows) @test(sake::guests ddslots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_private_data(ctx: &mut Ctx<'_, '_, Ddraw>, (this, key, out, size): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetPrivateData";
    surface(ctx.dll(), API, this.0)?;
    let key_bytes = read_guid(ctx, API, key.get())?;
    let Some(bytes) = surface(ctx.dll(), API, this.0)?.private_data.get(&key_bytes) else {
        return Ok(Reply::Return(DDERR_NOTFOUND));
    };
    let bytes = bytes.clone();
    let needed = u32::try_from(bytes.len()).map_err(|_| sake::win::state("面に付けたデータの大きさ"))?;
    let room = read_word(ctx, API, size.get())?;
    write_out(ctx, API, size.get(), &needed.to_le_bytes())?;
    let result = private_room(needed, room);
    if result == DD_OK {
        write_out(ctx, API, out.get(), &bytes)?;
    }
    Ok(Reply::Return(result))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 鍵のデータを外して DD_OK。無ければ 0x887600ff @test(sake::guests ddsurfq::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。面は変えない
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn free_private_data(ctx: &mut Ctx<'_, '_, Ddraw>, (this, key): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::FreePrivateData";
    surface(ctx.dll(), API, this.0)?;
    let key_bytes = read_guid(ctx, API, key.get())?;
    if surface_mut(ctx.dll_mut(), API, this.0)?.private_data.remove(&key_bytes).is_none() {
        return Ok(Reply::Return(DDERR_NOTFOUND));
    }
    Ok(Reply::Return(DD_OK))
}
