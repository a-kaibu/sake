//! IDirect3D7 の列挙の呼び返し (EnumDevices) と、装置の texture 形式の列挙。

use crate::win::series::{self, OnZero};
use crate::guest::Va;
use crate::win::args::{ComObject, Param};
use crate::win::cases::DdrawCase;

use super::super::api::DD_OK;
use super::super::tables::{DEVICES, FORMATS};
use super::super::Kind;
use super::{E_INVALIDARG, device7};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::win::api::unsupported;
use crate::win::callback::Arg;
use crate::win::Reply;

const API: &str = "IDirect3D7::EnumDevices";

/// 最初の装置で呼び返しを呼ぶ。装置が無ければ (ありえない) DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Param)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn enum_devices(ctx: &mut Ctx<'_, '_, Ddraw>, (this, target, context): (ComObject, Va, Param)) -> Result<Reply, End> {
    require_d3d7(ctx.dll(), API, this.0)?;
    let devices = DEVICES.iter().map(|dev| vec![Arg::Block(dev.desc.to_vec()), Arg::Block(dev.name.to_vec()), Arg::Block(dev.caps.to_vec()), Arg::Value(context.0)]);
    Ok(series::each(target, devices.collect(), OnZero::Stop, DD_OK))
}


const API_ENUM_FORMATS: &str = "IDirect3DDevice7::EnumTextureFormats";

/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`。呼び返しが NULL なら E_INVALIDARG
///   @test(sake::guests d3d7fmt::the_default_host_matches_windows)
/// - 後: 最初の形式で呼び返しを呼ぶ @test(sake::guests d3d7fmt::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Param)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn enum_texture_formats(ctx: &mut Ctx<'_, '_, Ddraw>, (this, target, context): (ComObject, Va, Param)) -> Result<Reply, End> {
    let _ = device7(ctx.dll(), API_ENUM_FORMATS, this.0)?;
    if target.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let formats = FORMATS.iter().map(|format| vec![Arg::Block(format.to_vec()), Arg::Value(context.0)]);
    Ok(series::each(target, formats.collect(), OnZero::Stop, DD_OK))
}

/// `this` が IDirect3D7 のオブジェクトであることを確かめる。
fn require_d3d7(ddraw: &Ddraw, api: &'static str, this: u32) -> Result<(), End> {
    let object = ddraw.objects.get(&this).ok_or(unsupported(api, DdrawCase::NotDirectDrawObject))?;
    if !matches!(object.kind, Kind::Direct3d { .. }) {
        return Err(unsupported(api, DdrawCase::NotDirect3d7));
    }
    Ok(())
}

/// 深度の形式 — このマシンの実機は 16 ビットのひとつだけ (d3d7zbuf.golden の zfmt)。
/// 8 個の DWORD: size 32・flags 0x400 (ZBUFFER)・fourcc 0・深さ 16・0・0xffff・0・0。
const ZFORMAT: [u32; 8] = [32, 0x400, 0, 16, 0, 0xffff, 0, 0];

/// 深度の形式ひとつで呼び返しを呼ぶ。結果に関わらず DD_OK (形式はひとつだけ)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va, Param)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn enum_zbuffer_formats(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _guid, target, context): (ComObject, Va, Va, Param)) -> Result<Reply, End> {
    const API: &str = "IDirect3D7::EnumZBufferFormats";
    require_d3d7(ctx.dll(), API, this.0)?;
    let bytes: Vec<u8> = crate::guest::le_bytes(&ZFORMAT);
    let args = vec![Arg::Block(bytes), Arg::Value(context.0)];
    Ok(series::each(target, vec![args], OnZero::Stop, DD_OK))
}

/// # 契約
/// - 拒む: IDirect3D7 のオブジェクトでなければ `End`
/// - 後: 管理テクスチャを持たない実装なので何もせず DD_OK (実機: d3d7load.golden の evict)
///   @test(sake::guests d3d7load::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn evict_managed_textures(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API_EVICT: &str = "IDirect3D7::EvictManagedTextures";
    require_d3d7(ctx.dll(), API_EVICT, this.0)?;
    Ok(Reply::Return(DD_OK))
}

