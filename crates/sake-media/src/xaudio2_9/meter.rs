//! 音量メーター (CreateAudioVolumeMeter) の COM のオブジェクト。IXAPO と IXAPOParameters は別のポインタで、参照の数は共通。
//! 値の計算は [`sake_xaudio2_core::meter`]。

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_save::Save;
use sake_xaudio2_core::volume_meter::objects::{self, Face, Wanting};
use sake_xaudio2_core::volume_meter::{
    Calls, Faces, FormatSupport, Handing, Registration, calc_frames, get_parameters, ignore_settings, lock_for_process, process, reset,
    unlock_for_process,
};

use super::state::Xaudio2;

/// CreateAudioVolumeMeter の表。
pub(crate) static APIS: [Api; 1] = [api!(Xaudio2_9, "CreateAudioVolumeMeter", narrow step(calls) objects::Create)];

/// 音量メーターの IXAPO。
pub(crate) static METER: Interface = Interface {
    module: sake::win::api::Dll::Xaudio2_9,
    name: "IXAPOVolumeMeter",
    slots: &[
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::QueryInterface", narrow pure(calls) objects::query_interface)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::AddRef", narrow pure(calls) objects::add_ref)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::Release", narrow step(calls) objects::Release)),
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
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::QueryInterface", narrow pure(calls) objects::query_interface)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::AddRef", narrow pure(calls) objects::add_ref)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::Release", narrow step(calls) objects::Release)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::SetParameters", narrow pure(calls) ignore_settings)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::GetParameters", narrow pure(calls) get_parameters)),
    ],
};

/// 音量メーターのメソッドの借りるもの。
pub(crate) fn calls<'a>(ctx: &'a mut Ctx<'_, '_, Xaudio2>) -> Calls<'a> {
    let process = ctx.process();
    let (dll, _, env) = ctx.parts();
    Calls { guest: Guest::new(env, process), meters: &mut dll.meters }
}

impl Carry<Xaudio2> for Wanting {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Xaudio2>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let address = match self {
            Wanting::Make(Face::Meter) => ctx.com_object(&METER)?,
            Wanting::Make(Face::Parameters) => ctx.com_object(&PARAMETERS)?,
            Wanting::Free(Faces { meter, parameters }) => {
                ctx.free_com_object(meter)?;
                ctx.free_com_object(parameters)?;
                0
            }
        };
        Ok(Carried::Now(address, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("音量メーターの区画の頼みは待たない"))
    }
}
