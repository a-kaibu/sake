//! 音量メーター (CreateAudioVolumeMeter) の COM のオブジェクト。IXAPO と IXAPOParameters は別のポインタで、参照の数は共通。
//! 値の計算は [`sake_xaudio2_core::meter`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{IID_IUNKNOWN, Interface, Slot, guid, wanted_iid};
use sake::win::state;
use sake::win::step::Guest;
use sake_xaudio2_core::volume_meter::{
    Calls, Faces, FormatSupport, Handing, Held, Registration, calc_frames, get_parameters, ignore_settings, lock_for_process, process, reset,
    unlock_for_process,
};

use super::S_OK;
use super::state::Xaudio2;

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;

/// CreateAudioVolumeMeter の表。
pub(crate) static APIS: [Api; 1] = [api!(Xaudio2_9, "CreateAudioVolumeMeter", create)];

/// 音量メーターの IXAPO。
pub(crate) static METER: Interface = Interface {
    module: sake::win::api::Dll::Xaudio2_9,
    name: "IXAPOVolumeMeter",
    slots: &[
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::QueryInterface", query_interface)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::AddRef", add_ref)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::Release", release)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::GetRegistrationProperties", narrow step(calls) Handing<Registration>)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::IsInputFormatSupported", narrow step(calls) Handing<FormatSupport>)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::IsOutputFormatSupported", narrow step(calls) Handing<FormatSupport>)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::Initialize", narrow pure(calls) ignore_settings)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::Reset", narrow pure(calls) reset)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::LockForProcess", narrow pure(calls) lock_for_process)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::UnlockForProcess", narrow pure(calls) unlock_for_process)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::Process", narrow pure(calls) process)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::CalcInputFrames", narrow pure(calls) calc_frames)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::CalcOutputFrames", narrow pure(calls) calc_frames)),
    ],
};

/// 音量メーターの IXAPOParameters。
pub(crate) static PARAMETERS: Interface = Interface {
    module: sake::win::api::Dll::Xaudio2_9,
    name: "IXAPOParametersVolumeMeter",
    slots: &[
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::QueryInterface", query_interface)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::AddRef", add_ref)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::Release", release)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::SetParameters", narrow pure(calls) ignore_settings)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::GetParameters", narrow pure(calls) get_parameters)),
    ],
};

/// CreateAudioVolumeMeter。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (Va,)) -> Result<Reply, End>)]
pub(crate) fn create(ctx: &mut Ctx<'_, '_, Xaudio2>, (out,): (Va,)) -> Result<Reply, End> {
    let object = ctx.com_object(&METER)?;
    let parameters = ctx.com_object(&PARAMETERS)?;
    if let Err(reply) = ctx.write_or_raise(out, &object.to_le_bytes())? {
        return Ok(reply);
    }
    ctx.dll_mut().meters.insert(Faces { meter: object, parameters });
    Ok(Reply::Return(S_OK))
}

/// 音量メーターのメソッドの借りるもの。
fn calls<'a>(ctx: &'a mut Ctx<'_, '_, Xaudio2>) -> Calls<'a> {
    let process = ctx.process();
    let (dll, _, env) = ctx.parts();
    Calls { guest: Guest::new(env, process), meters: &mut dll.meters }
}

/// 面 `this` の音量メーターの IXAPO の番地。
fn owner(ctx: &Ctx<'_, '_, Xaudio2>, this: u32) -> Result<u32, End> {
    ctx.dll().meters.owner(this).map_err(|_| state("XAudio2 の音量メーターでないポインタ"))
}

/// 面 `this` の音量メーター。
fn held<'a>(ctx: &'a mut Ctx<'_, '_, Xaudio2>, this: u32) -> Result<&'a mut Held, End> {
    ctx.dll_mut().meters.held(this).map_err(|_| state("XAudio2 の音量メーターが無い"))
}

/// QueryInterface。IUnknown と IXAPO は同じポインタ、IXAPOParameters は別のポインタ。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_interface(ctx: &mut Ctx<'_, '_, Xaudio2>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    let object = owner(ctx, this.0)?;
    let wanted = match wanted_iid(ctx, iid, out)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    let found = if wanted == IID_IUNKNOWN || wanted == guid(0xA410B984_9839_4819_A0BE_2856AE6B3ADB) {
        object
    } else if wanted == guid(0x26D95C66_80F2_499A_AD54_5AE7F01C6D98) {
        held(ctx, object)?.parameters
    } else {
        return Ok(Reply::Return(E_NOINTERFACE));
    };
    held(ctx, object)?.meter.add_ref();
    Ok(Reply::after(ctx.write_or_raise(out, &found.to_le_bytes())?, Reply::Return(S_OK)))
}

/// AddRef。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn add_ref(ctx: &mut Ctx<'_, '_, Xaudio2>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(held(ctx, this.0)?.meter.add_ref()))
}

/// Release。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, Xaudio2>, (this,): (ComObject,)) -> Result<Reply, End> {
    let object = owner(ctx, this.0)?;
    let left = held(ctx, object)?.meter.release();
    if left == 0 {
        let parameters = ctx.dll_mut().meters.remove(object).ok_or(state("XAudio2 の音量メーターが無い"))?;
        ctx.free_com_object(object)?;
        ctx.free_com_object(parameters)?;
    }
    Ok(Reply::Return(left))
}
