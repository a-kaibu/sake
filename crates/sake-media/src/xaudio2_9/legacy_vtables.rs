//! 2.7 のインターフェイスの仮想関数の表。並びは DirectX SDK (June 2010) の XAudio2.h の宣言の順。
use sake_xaudio2_core::control::engine as engine_requests;
use sake_xaudio2_core::queries::{get_effect_state, get_channel_volumes, get_filter_parameters, get_frequency_ratio, get_legacy_state, get_legacy_voice_details, get_output_filter_parameters, get_output_matrix, get_volume};
use super::life::living;
use super::state::{controlling, looking};
use sake_xaudio2_core::lifecycle::{self, Life};
use sake_xaudio2_core::control::Control;
use sake_xaudio2_core::control::objects;
use sake_xaudio2_core::control::resting::{self as pausing, Resting};
use sake_xaudio2_core::control::routing::SetOutputVoices;
use sake_xaudio2_core::control::effects::{DisableEffect, EnableEffect, GetParameters, SetParameters};
use sake_xaudio2_core::control::mixing::{SetChannelVolumes, SetFilter, SetOutputFilter, SetOutputMatrix, SetVolume};
use sake_xaudio2_core::control::playing::{Discontinuity, ExitLoop, FlushSourceBuffers, SetRate, SetRatio, Start, Stop, Submit};
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// IXAudio2 (2.7)。
pub(crate) static IXAUDIO2: Interface = Interface {
    module: sake::win::api::Dll::Xaudio2_7,
    name: "IXAudio2",
    slots: &[
        Slot::Api(api!(Xaudio2_7, "IXAudio2::QueryInterface", narrow step(controlling) objects::QueryInterface)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2::AddRef", narrow step(controlling) Control<engine_requests::AddRef>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2::Release", narrow step(living) Life<lifecycle::Release>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2::GetDeviceCount", narrow step(controlling) Control<engine_requests::DeviceCount>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2::GetDeviceDetails", narrow step(controlling) Control<engine_requests::DeviceDetails>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2::Initialize", narrow step(controlling) Control<engine_requests::Initialize>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2::RegisterForCallbacks", narrow step(controlling) Control<engine_requests::Register>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2::UnregisterForCallbacks", narrow step(controlling) Resting<pausing::Unregister>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2::CreateSourceVoice", narrow step(living) Life<lifecycle::CreateSource>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2::CreateSubmixVoice", narrow step(living) Life<lifecycle::CreateSubmix>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2::CreateMasteringVoice", narrow step(living) Life<lifecycle::CreateMasteringLegacy>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2::StartEngine", narrow step(controlling) Control<engine_requests::StartEngine>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2::StopEngine", narrow step(controlling) Resting<pausing::StopEngine>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2::CommitChanges", narrow step(controlling) Control<engine_requests::Commit>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2::GetPerformanceData", narrow step(controlling) Control<engine_requests::Performance>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2::SetDebugConfiguration", narrow step(controlling) Control<engine_requests::DebugConfiguration>)),
    ],
};

/// IXAudio2 の IUnknown (2.7)。
pub(crate) static IXAUDIO2_UNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::Xaudio2_7,
    name: "IXAudio2Unknown",
    slots: &[
        Slot::Api(api!(Xaudio2_7, "IXAudio2::QueryInterface", narrow step(controlling) objects::QueryInterface)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2::AddRef", narrow step(controlling) Control<engine_requests::AddRef>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2::Release", narrow step(living) Life<lifecycle::Release>)),
    ],
};

/// IXAudio2SourceVoice (2.7)。
pub(crate) static IXAUDIO2SOURCEVOICE: Interface = Interface {
    module: sake::win::api::Dll::Xaudio2_7,
    name: "IXAudio2SourceVoice",
    slots: &[
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetVoiceDetails", narrow pure(looking) get_legacy_voice_details)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetOutputVoices", narrow step(controlling) Control<SetOutputVoices>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetEffectChain", narrow step(living) Life<lifecycle::SetEffectChain>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::EnableEffect", narrow step(controlling) Control<EnableEffect>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::DisableEffect", narrow step(controlling) Control<DisableEffect>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetEffectState", narrow pure(looking) get_effect_state)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetEffectParameters", narrow step(controlling) Control<SetParameters>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetEffectParameters", narrow step(controlling) Control<GetParameters>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetFilterParameters", narrow step(controlling) Control<SetFilter>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetFilterParameters", narrow pure(looking) get_filter_parameters)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetOutputFilterParameters", narrow step(controlling) Control<SetOutputFilter>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetOutputFilterParameters", narrow pure(looking) get_output_filter_parameters)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetVolume", narrow step(controlling) Control<SetVolume>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetVolume", narrow pure(looking) get_volume)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetChannelVolumes", narrow step(controlling) Control<SetChannelVolumes>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetChannelVolumes", narrow pure(looking) get_channel_volumes)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetOutputMatrix", narrow step(controlling) Control<SetOutputMatrix>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetOutputMatrix", narrow pure(looking) get_output_matrix)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::DestroyVoice", narrow step(living) Life<lifecycle::DestroyVoice>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2SourceVoice::Start", narrow step(controlling) Control<Start>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2SourceVoice::Stop", narrow step(controlling) Control<Stop>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2SourceVoice::SubmitSourceBuffer", narrow step(controlling) Control<Submit>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2SourceVoice::FlushSourceBuffers", narrow step(controlling) Control<FlushSourceBuffers>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2SourceVoice::Discontinuity", narrow step(controlling) Control<Discontinuity>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2SourceVoice::ExitLoop", narrow step(controlling) Control<ExitLoop>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2SourceVoice::GetState", narrow pure(looking) get_legacy_state)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2SourceVoice::SetFrequencyRatio", narrow step(controlling) Control<SetRatio>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2SourceVoice::GetFrequencyRatio", narrow pure(looking) get_frequency_ratio)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2SourceVoice::SetSourceSampleRate", narrow step(controlling) Control<SetRate>)),
    ],
};

/// IXAudio2SubmixVoice (2.7)。
pub(crate) static IXAUDIO2SUBMIXVOICE: Interface = Interface {
    module: sake::win::api::Dll::Xaudio2_7,
    name: "IXAudio2SubmixVoice",
    slots: &[
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetVoiceDetails", narrow pure(looking) get_legacy_voice_details)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetOutputVoices", narrow step(controlling) Control<SetOutputVoices>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetEffectChain", narrow step(living) Life<lifecycle::SetEffectChain>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::EnableEffect", narrow step(controlling) Control<EnableEffect>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::DisableEffect", narrow step(controlling) Control<DisableEffect>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetEffectState", narrow pure(looking) get_effect_state)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetEffectParameters", narrow step(controlling) Control<SetParameters>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetEffectParameters", narrow step(controlling) Control<GetParameters>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetFilterParameters", narrow step(controlling) Control<SetFilter>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetFilterParameters", narrow pure(looking) get_filter_parameters)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetOutputFilterParameters", narrow step(controlling) Control<SetOutputFilter>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetOutputFilterParameters", narrow pure(looking) get_output_filter_parameters)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetVolume", narrow step(controlling) Control<SetVolume>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetVolume", narrow pure(looking) get_volume)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetChannelVolumes", narrow step(controlling) Control<SetChannelVolumes>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetChannelVolumes", narrow pure(looking) get_channel_volumes)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetOutputMatrix", narrow step(controlling) Control<SetOutputMatrix>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetOutputMatrix", narrow pure(looking) get_output_matrix)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::DestroyVoice", narrow step(living) Life<lifecycle::DestroyVoice>)),
    ],
};

/// IXAudio2MasteringVoice (2.7) — GetChannelMask は無い。
pub(crate) static IXAUDIO2MASTERINGVOICE: Interface = Interface {
    module: sake::win::api::Dll::Xaudio2_7,
    name: "IXAudio2MasteringVoice",
    slots: &[
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetVoiceDetails", narrow pure(looking) get_legacy_voice_details)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetOutputVoices", narrow step(controlling) Control<SetOutputVoices>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetEffectChain", narrow step(living) Life<lifecycle::SetEffectChain>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::EnableEffect", narrow step(controlling) Control<EnableEffect>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::DisableEffect", narrow step(controlling) Control<DisableEffect>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetEffectState", narrow pure(looking) get_effect_state)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetEffectParameters", narrow step(controlling) Control<SetParameters>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetEffectParameters", narrow step(controlling) Control<GetParameters>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetFilterParameters", narrow step(controlling) Control<SetFilter>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetFilterParameters", narrow pure(looking) get_filter_parameters)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetOutputFilterParameters", narrow step(controlling) Control<SetOutputFilter>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetOutputFilterParameters", narrow pure(looking) get_output_filter_parameters)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetVolume", narrow step(controlling) Control<SetVolume>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetVolume", narrow pure(looking) get_volume)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetChannelVolumes", narrow step(controlling) Control<SetChannelVolumes>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetChannelVolumes", narrow pure(looking) get_channel_volumes)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::SetOutputMatrix", narrow step(controlling) Control<SetOutputMatrix>)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::GetOutputMatrix", narrow pure(looking) get_output_matrix)),
        Slot::Api(api!(Xaudio2_7, "IXAudio2Voice::DestroyVoice", narrow step(living) Life<lifecycle::DestroyVoice>)),
    ],
};

/// 2.7 のインターフェイスの全て。
pub(crate) static INTERFACES: [&Interface; 5] = [&IXAUDIO2, &IXAUDIO2_UNKNOWN, &IXAUDIO2SOURCEVOICE, &IXAUDIO2SUBMIXVOICE, &IXAUDIO2MASTERINGVOICE];
