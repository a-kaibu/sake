//! デバイスに尋ねる方法と、直ちの文脈。
use super::*;

/// ID3D11Device::GetFeatureLevel。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 作ったときの段 @test(sake::guests d3d11device::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn get_feature_level(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().level_now("ID3D11Device::GetFeatureLevel", this.0)?))
}

/// ID3D11Device::GetCreationFlags。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 作った旗 @test(sake::guests d3d11device::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn get_creation_flags(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().device("ID3D11Device::GetCreationFlags", this.0)?.1.flags))
}

/// ID3D11Device::GetDeviceRemovedReason — ソフトウェアの描画器の装置は外れない。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: S_OK @test(sake::guests d3d11device::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn get_device_removed_reason(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().device("ID3D11Device::GetDeviceRemovedReason", this.0)?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11Device::GetExceptionMode。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 最後に受けた旗、初めは 0 @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests d3d11tags::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn get_exception_mode(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().device("ID3D11Device::GetExceptionMode", this.0)?.1.raise))
}

/// ID3D11Device::SetExceptionMode。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 0 か D3D11_RAISE_FLAG_DRIVER_INTERNAL_ERROR (1) なら持って S_OK、他は何も変えず E_INVALIDARG @test(sake::guests d3d11tags::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Flags)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn set_exception_mode(ctx: &mut Ctx<'_, '_, Dxgi>, (this, flags): (ComObject, Flags)) -> Result<Reply, End> {
    let device = ctx.dll_mut().device_mut("ID3D11Device::SetExceptionMode", this.0)?;
    if flags.0 > 1 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    device.raise = flags.0;
    Ok(Reply::Return(S_OK))
}

/// ID3D11Device::CheckCounterInfo — ソフトウェアの描画器は、装置ごとの数え上げを持たない。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 最後の番号 0、同時の数 0、見分けられる並びの単位 1 を書く @test(sake::guests d3d11tags::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn check_counter_info(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CheckCounterInfo";
    ctx.dll().device(API, this.0)?;
    put(ctx, API, out.get(), &[0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0])?;
    Ok(Reply::Return(0))
}

/// ID3D11Device::CheckCounter — ソフトウェアの描画器は、装置ごとの数え上げを持たない。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: どの種類でも出力先に触らず E_INVALIDARG @test(sake::guests d3d11tags::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va, Va, Va, Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn check_counter(ctx: &mut Ctx<'_, '_, Dxgi>, (this, _desc, _type, _active, _name, _names, _units, _unit, _text, _texts): (ComObject, Va, Va, Va, Va, Va, Va, Va, Va, Va)) -> Result<Reply, End> {
    ctx.dll().device("ID3D11Device::CheckCounter", this.0)?;
    Ok(Reply::Return(E_INVALIDARG))
}

/// ID3D11Device::CreateCounter — ソフトウェアの描画器は、装置ごとの数え上げを持たない。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: どの種類でも出力先に触らず E_INVALIDARG @test(sake::guests d3d11tags::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_counter(ctx: &mut Ctx<'_, '_, Dxgi>, (this, _desc, _out): (ComObject, Va, Va)) -> Result<Reply, End> {
    ctx.dll().device("ID3D11Device::CreateCounter", this.0)?;
    Ok(Reply::Return(E_INVALIDARG))
}

/// ID3D11Device::GetImmediateContext と、版 1・2 の装置の同じ方法 (文脈の面は一つ)。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 直ちの文脈の主な面を書き、参照を一つ増やす @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn get_immediate_context(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::GetImmediateContext";
    let (device, state) = ctx.dll().device(API, this.0)?;
    if state.draws_nothing() {
        // 何も描かないドライバの装置の文脈が描かないことは、まだ描く側に無い。文脈を渡さない。
        return Err(unsupported(API, D3d11Case::DriverType));
    }
    let context = ctx.dll().immediate(device)?;
    ctx.dll_mut().retain(context)?;
    let addr = face(ctx, context, Face::Main)?;
    put(ctx, API, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(0))
}

/// ID3D10Device1::GetFeatureLevel。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 作ったときの段 @test(sake::guests d3d10make::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn get_feature_level_ten(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().level_now("ID3D10Device1::GetFeatureLevel", this.0)?))
}
