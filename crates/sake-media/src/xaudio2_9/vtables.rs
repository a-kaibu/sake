//! インターフェイスの仮想関数の表。並びは Windows SDK の xaudio2.h の宣言の順。

use super::effects::{get_effect_parameters, get_effect_state, set_effect_chain, set_effect_parameters, enable_effect, disable_effect};
use super::engine::{add_ref, commit, get_performance_data, query_interface, register, release, set_debug_configuration, start_engine, stop_engine, unregister};
use super::meter::{METER, PARAMETERS};
use super::making::{create_mastering_voice, create_source_voice, create_submix_voice};
use sake_xaudio2_core::queries::{get_channel_mask, get_channel_volumes, get_filter_parameters, get_frequency_ratio, get_output_filter_parameters, get_output_matrix, get_state, get_voice_details, get_volume};
use super::state::looking;
use super::source::{discontinuity, exit_loop, flush_source_buffers, set_frequency_ratio, set_source_sample_rate, start, stop, submit_source_buffer};
use super::voice::{destroy_voice, set_channel_volumes, set_filter_parameters, set_output_filter_parameters, set_output_matrix, set_output_voices, set_volume};
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// IXAudio2 (2.9)。
pub(crate) static IXAUDIO2: Interface = Interface {
    module: sake::win::api::Dll::Xaudio2_9,
    name: "IXAudio2",
    slots: &[
        Slot::Api(api!(Xaudio2_9, "IXAudio2::QueryInterface", query_interface)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2::AddRef", add_ref)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2::Release", release)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2::RegisterForCallbacks", register)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2::UnregisterForCallbacks", unregister)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2::CreateSourceVoice", create_source_voice)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2::CreateSubmixVoice", create_submix_voice)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2::CreateMasteringVoice", create_mastering_voice)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2::StartEngine", start_engine)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2::StopEngine", stop_engine)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2::CommitChanges", commit)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2::GetPerformanceData", get_performance_data)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2::SetDebugConfiguration", set_debug_configuration)),
    ],
};

/// IXAudio2 の IUnknown — Windows は本体と別のポインタを返し、参照の数は共通 (guest/xaudiogap.golden の query)。
pub(crate) static IXAUDIO2_UNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::Xaudio2_9,
    name: "IXAudio2Unknown",
    slots: &[
        Slot::Api(api!(Xaudio2_9, "IXAudio2::QueryInterface", query_interface)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2::AddRef", add_ref)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2::Release", release)),
    ],
};

/// IXAudio2SourceVoice。
pub(crate) static IXAUDIO2SOURCEVOICE: Interface = Interface {
    module: sake::win::api::Dll::Xaudio2_9,
    name: "IXAudio2SourceVoice",
    slots: &[
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetVoiceDetails", narrow pure(looking) get_voice_details)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetOutputVoices", set_output_voices)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetEffectChain", set_effect_chain)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::EnableEffect", enable_effect)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::DisableEffect", disable_effect)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetEffectState", get_effect_state)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetEffectParameters", set_effect_parameters)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetEffectParameters", get_effect_parameters)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetFilterParameters", set_filter_parameters)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetFilterParameters", narrow pure(looking) get_filter_parameters)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetOutputFilterParameters", set_output_filter_parameters)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetOutputFilterParameters", narrow pure(looking) get_output_filter_parameters)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetVolume", set_volume)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetVolume", narrow pure(looking) get_volume)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetChannelVolumes", set_channel_volumes)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetChannelVolumes", narrow pure(looking) get_channel_volumes)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetOutputMatrix", set_output_matrix)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetOutputMatrix", narrow pure(looking) get_output_matrix)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::DestroyVoice", destroy_voice)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2SourceVoice::Start", start)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2SourceVoice::Stop", stop)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2SourceVoice::SubmitSourceBuffer", submit_source_buffer)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2SourceVoice::FlushSourceBuffers", flush_source_buffers)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2SourceVoice::Discontinuity", discontinuity)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2SourceVoice::ExitLoop", exit_loop)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2SourceVoice::GetState", narrow pure(looking) get_state)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2SourceVoice::SetFrequencyRatio", set_frequency_ratio)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2SourceVoice::GetFrequencyRatio", narrow pure(looking) get_frequency_ratio)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2SourceVoice::SetSourceSampleRate", set_source_sample_rate)),
    ],
};

/// IXAudio2SubmixVoice — IXAudio2Voice の方法だけ。
pub(crate) static IXAUDIO2SUBMIXVOICE: Interface = Interface {
    module: sake::win::api::Dll::Xaudio2_9,
    name: "IXAudio2SubmixVoice",
    slots: &[
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetVoiceDetails", narrow pure(looking) get_voice_details)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetOutputVoices", set_output_voices)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetEffectChain", set_effect_chain)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::EnableEffect", enable_effect)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::DisableEffect", disable_effect)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetEffectState", get_effect_state)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetEffectParameters", set_effect_parameters)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetEffectParameters", get_effect_parameters)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetFilterParameters", set_filter_parameters)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetFilterParameters", narrow pure(looking) get_filter_parameters)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetOutputFilterParameters", set_output_filter_parameters)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetOutputFilterParameters", narrow pure(looking) get_output_filter_parameters)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetVolume", set_volume)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetVolume", narrow pure(looking) get_volume)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetChannelVolumes", set_channel_volumes)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetChannelVolumes", narrow pure(looking) get_channel_volumes)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetOutputMatrix", set_output_matrix)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetOutputMatrix", narrow pure(looking) get_output_matrix)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::DestroyVoice", destroy_voice)),
    ],
};

/// IXAudio2MasteringVoice。
pub(crate) static IXAUDIO2MASTERINGVOICE: Interface = Interface {
    module: sake::win::api::Dll::Xaudio2_9,
    name: "IXAudio2MasteringVoice",
    slots: &[
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetVoiceDetails", narrow pure(looking) get_voice_details)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetOutputVoices", set_output_voices)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetEffectChain", set_effect_chain)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::EnableEffect", enable_effect)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::DisableEffect", disable_effect)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetEffectState", get_effect_state)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetEffectParameters", set_effect_parameters)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetEffectParameters", get_effect_parameters)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetFilterParameters", set_filter_parameters)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetFilterParameters", narrow pure(looking) get_filter_parameters)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetOutputFilterParameters", set_output_filter_parameters)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetOutputFilterParameters", narrow pure(looking) get_output_filter_parameters)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetVolume", set_volume)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetVolume", narrow pure(looking) get_volume)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetChannelVolumes", set_channel_volumes)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetChannelVolumes", narrow pure(looking) get_channel_volumes)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::SetOutputMatrix", set_output_matrix)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::GetOutputMatrix", narrow pure(looking) get_output_matrix)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2Voice::DestroyVoice", destroy_voice)),
        Slot::Api(api!(Xaudio2_9, "IXAudio2MasteringVoice::GetChannelMask", narrow pure(looking) get_channel_mask)),
    ],
};

/// この DLL のインターフェイスの全て。
pub(crate) static INTERFACES: [&Interface; 7] = [&IXAUDIO2, &IXAUDIO2_UNKNOWN, &IXAUDIO2SOURCEVOICE, &IXAUDIO2SUBMIXVOICE, &IXAUDIO2MASTERINGVOICE, &METER, &PARAMETERS];
