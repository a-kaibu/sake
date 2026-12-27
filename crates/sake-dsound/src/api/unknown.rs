//! IUnknown の関数。

use sake::win::args::ComObject;
use crate::cases::DsoundCase;
use super::super::Kind;
use super::super::version::device_answers;
use sake::end::End;
use sake::win::ctx::Ctx;
use super::super::Dsound;
use sake::guest::Va;
use sake::win::api::unsupported;
use sake::win::ole32::com::IID_IUNKNOWN;
use sake::win::Reply;
use super::*;

/// QueryInterface — 実機の行列 (dsound.golden):
/// - 装置に IID_IDirectSound は同じポインタ、IID_IUnknown は**別のポインタ** (qi-unk-same=0)
/// - 他は全て E_NOINTERFACE
///
/// # 契約
/// - 拒む: DirectSound のオブジェクトでない、読めない IID、書けない出力先、作れない IUnknown なら `End`
/// - 後: 実機の行列どおり IID_IDirectSound は本体、IID_IUnknown は別の facade、他は NULL と E_NOINTERFACE @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn query_interface(ctx: &mut Ctx<'_, '_, Dsound>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectSound::QueryInterface";
    let wanted = dread(ctx, API, iid.get(), 16)?;
    match dobject(ctx, API, this.0)? {
        Kind::Device(device) => {
            if device_answers(device.version, wanted == IID_IDIRECTSOUND, wanted == IID_IDIRECTSOUND8) {
                dretain(ctx, API, this.0)?;
                dwrite(ctx, API, out.get(), &this.0.to_le_bytes())?;
                Ok(Reply::Return(DS_OK))
            } else if wanted == IID_IUNKNOWN {
                let addr = dnew_object(ctx, &super::super::vtables::IDIRECTSOUND_UNKNOWN, Kind::DeviceUnknown { device: this.0, holds: false })?;
                dwrite(ctx, API, out.get(), &addr.to_le_bytes())?;
                Ok(Reply::Return(DS_OK))
            } else {
                dwrite(ctx, API, out.get(), &0u32.to_le_bytes())?;
                Ok(Reply::Return(E_NOINTERFACE))
            }
        }
        Kind::DeviceUnknown { device, .. } => {
            let device = *device;
            if wanted == IID_IDIRECTSOUND8 {
                return Err(unsupported(API, DsoundCase::UnmeasuredFacadeQuery));
            }
            if wanted == IID_IUNKNOWN {
                dretain(ctx, API, this.0)?;
                dwrite(ctx, API, out.get(), &this.0.to_le_bytes())?;
                Ok(Reply::Return(DS_OK))
            } else if wanted == IID_IDIRECTSOUND {
                dretain(ctx, API, device)?;
                dwrite(ctx, API, out.get(), &device.to_le_bytes())?;
                Ok(Reply::Return(DS_OK))
            } else {
                dwrite(ctx, API, out.get(), &0u32.to_le_bytes())?;
                Ok(Reply::Return(E_NOINTERFACE))
            }
        }
        Kind::Buffer(_) | Kind::BufferUnknown { .. } => super::super::buffer::query_interface_buffer(ctx, this.0, iid.get(), out.get()),
        Kind::Notify { .. } | Kind::NotifyUnknown { .. } => super::super::notify::query_interface_notify(ctx, this.0, iid.get(), out.get()),
    }
}

/// AddRef — 参照を一つ増やして増やした後の数を返す。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn add_ref(ctx: &mut Ctx<'_, '_, Dsound>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(dretain(ctx, "IDirectSound::AddRef", this.0)?))
}

/// Release — 参照を一つ手放して手放した後の数を返す。0 ならオブジェクトを外す。
///
/// # 契約
/// - 拒む: DirectSound のオブジェクトでなければ `End`
/// - 後: 参照を一つ減らして残りの数を返す。0 ならオブジェクトと区画を外す @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn release(ctx: &mut Ctx<'_, '_, Dsound>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(ddrop(ctx, "IDirectSound::Release", this.0)?))
}
