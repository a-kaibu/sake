//! IDXGIDevice の優先度と遅延、Trim。
use super::*;

/// IDXGIDevice::SetGPUThreadPriority。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: -7 から 7 なら持って S_OK、他は何も変えず E_INVALIDARG @test(sake::guests dxgiresource::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, WorkOrder)) -> Result<Reply, End>)]
pub(crate) fn set_thread_priority(ctx: &mut Ctx<'_, '_, Dxgi>, (this, value): (ComObject, WorkOrder)) -> Result<Reply, End> {
    let device = ctx.dll_mut().device_mut("IDXGIDevice::SetGPUThreadPriority", this.0)?;
    if !(-7..=7).contains(&value.0) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    device.urgency = value.0;
    Ok(Reply::Return(S_OK))
}

/// IDXGIDevice::GetGPUThreadPriority。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 最後に受けた順、初めは 0 を書いて S_OK。出力先が NULL なら E_INVALIDARG @test(sake::guests dxgiresource::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn get_thread_priority(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIDevice::GetGPUThreadPriority";
    let value = ctx.dll().device(API, this.0)?.1.urgency;
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    put(ctx, API, out.get(), &value.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// IDXGIDevice::SetMaximumFrameLatency。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 0 から 16 なら持って S_OK、他は何も変えず DXGI_ERROR_INVALID_CALL @test(sake::guests dxgiresource::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Number)) -> Result<Reply, End>)]
pub(crate) fn set_frame_latency(ctx: &mut Ctx<'_, '_, Dxgi>, (this, value): (ComObject, Number)) -> Result<Reply, End> {
    /// 受ける最も大きい数。
    const DEEPEST: u32 = 16;
    let device = ctx.dll_mut().device_mut("IDXGIDevice::SetMaximumFrameLatency", this.0)?;
    if value.0 > DEEPEST {
        return Ok(Reply::Return(INVALID_CALL));
    }
    device.latency = value.0;
    Ok(Reply::Return(S_OK))
}

/// IDXGIDevice::GetMaximumFrameLatency。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 最後に受けた数、初めは 3 を書いて S_OK。出力先が NULL なら DXGI_ERROR_INVALID_CALL @test(sake::guests dxgiresource::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn get_frame_latency(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIDevice::GetMaximumFrameLatency";
    let value = ctx.dll().device(API, this.0)?.1.latency;
    if out.get() == 0 {
        return Ok(Reply::Return(INVALID_CALL));
    }
    put(ctx, API, out.get(), &value.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// IDXGIDevice3::Trim — 描画器の中の控えを手放す。sake の装置は控えを持たない。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: ゲストに見える状態は変わらない @test(sake::guests dxgiresource::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn trim(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().device("IDXGIDevice3::Trim", this.0)?;
    Ok(Reply::Return(0))
}
