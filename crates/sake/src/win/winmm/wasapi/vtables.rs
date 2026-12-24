//! 音の終端と WASAPI のインターフェイスの仮想関数の表。
//!
//! 並びは SDK の mmdeviceapi.h・propsys.h・audioclient.h の宣言の順で、guest/wasapi.h と同じ (sake-lint の com-vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

use super::client::{get_buffer, get_buffer_size, get_current_padding, get_device_period, get_mix_format, get_service, get_stream_latency, initialize, is_format_supported, release_buffer, reset, set_event_handle, start, stop};
use super::device::{activate, enum_audio_endpoints, get_count, get_data_flow, get_default_audio_endpoint, get_device, get_id, get_state, get_value, item, open_property_store};
use super::{add_ref, query_interface, release};
use crate::win::api::{Api, api};
use crate::win::ole32::com::{Interface, Slot};

/// IMMDeviceEnumerator。
pub static IMMDEVICEENUMERATOR: Interface = Interface {
    module: crate::win::api::Dll::Winmm,
    name: "IMMDeviceEnumerator",
    slots: &[
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::QueryInterface", typed query_interface)),
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::AddRef", typed add_ref)),
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::Release", typed release)),
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::EnumAudioEndpoints", typed enum_audio_endpoints)),
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::GetDefaultAudioEndpoint", typed get_default_audio_endpoint)),
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::GetDevice", typed get_device)),
        Slot::Missing("IMMDeviceEnumerator::RegisterEndpointNotificationCallback"),
        Slot::Missing("IMMDeviceEnumerator::UnregisterEndpointNotificationCallback"),
    ],
};

/// IMMDeviceCollection。
pub static IMMDEVICECOLLECTION: Interface = Interface {
    module: crate::win::api::Dll::Winmm,
    name: "IMMDeviceCollection",
    slots: &[
        Slot::Api(api!(Winmm, "IMMDeviceCollection::QueryInterface", typed query_interface)),
        Slot::Api(api!(Winmm, "IMMDeviceCollection::AddRef", typed add_ref)),
        Slot::Api(api!(Winmm, "IMMDeviceCollection::Release", typed release)),
        Slot::Api(api!(Winmm, "IMMDeviceCollection::GetCount", typed get_count)),
        Slot::Api(api!(Winmm, "IMMDeviceCollection::Item", typed item)),
    ],
};

/// IMMDevice。
pub static IMMDEVICE: Interface = Interface {
    module: crate::win::api::Dll::Winmm,
    name: "IMMDevice",
    slots: &[
        Slot::Api(api!(Winmm, "IMMDevice::QueryInterface", typed query_interface)),
        Slot::Api(api!(Winmm, "IMMDevice::AddRef", typed add_ref)),
        Slot::Api(api!(Winmm, "IMMDevice::Release", typed release)),
        Slot::Api(api!(Winmm, "IMMDevice::Activate", typed activate, loads SoundClient)),
        Slot::Api(api!(Winmm, "IMMDevice::OpenPropertyStore", typed open_property_store)),
        Slot::Api(api!(Winmm, "IMMDevice::GetId", typed get_id)),
        Slot::Api(api!(Winmm, "IMMDevice::GetState", typed get_state)),
    ],
};

/// IMMEndpoint。
pub static IMMENDPOINT: Interface = Interface {
    module: crate::win::api::Dll::Winmm,
    name: "IMMEndpoint",
    slots: &[
        Slot::Api(api!(Winmm, "IMMEndpoint::QueryInterface", typed query_interface)),
        Slot::Api(api!(Winmm, "IMMEndpoint::AddRef", typed add_ref)),
        Slot::Api(api!(Winmm, "IMMEndpoint::Release", typed release)),
        Slot::Api(api!(Winmm, "IMMEndpoint::GetDataFlow", typed get_data_flow)),
    ],
};

/// IPropertyStore。
pub static IPROPERTYSTORE: Interface = Interface {
    module: crate::win::api::Dll::Winmm,
    name: "IPropertyStore",
    slots: &[
        Slot::Api(api!(Winmm, "IPropertyStore::QueryInterface", typed query_interface)),
        Slot::Api(api!(Winmm, "IPropertyStore::AddRef", typed add_ref)),
        Slot::Api(api!(Winmm, "IPropertyStore::Release", typed release)),
        Slot::Missing("IPropertyStore::GetCount"),
        Slot::Missing("IPropertyStore::GetAt"),
        Slot::Api(api!(Winmm, "IPropertyStore::GetValue", typed get_value)),
        Slot::Missing("IPropertyStore::SetValue"),
        Slot::Missing("IPropertyStore::Commit"),
    ],
};

/// IAudioClient。
pub static IAUDIOCLIENT: Interface = Interface {
    module: crate::win::api::Dll::Winmm,
    name: "IAudioClient",
    slots: &[
        Slot::Api(api!(Winmm, "IAudioClient::QueryInterface", typed query_interface)),
        Slot::Api(api!(Winmm, "IAudioClient::AddRef", typed add_ref)),
        Slot::Api(api!(Winmm, "IAudioClient::Release", typed release)),
        Slot::Api(api!(Winmm, "IAudioClient::Initialize", typed initialize, loads SoundPrepare)),
        Slot::Api(api!(Winmm, "IAudioClient::GetBufferSize", typed get_buffer_size)),
        Slot::Api(api!(Winmm, "IAudioClient::GetStreamLatency", typed get_stream_latency)),
        Slot::Api(api!(Winmm, "IAudioClient::GetCurrentPadding", typed get_current_padding)),
        Slot::Api(api!(Winmm, "IAudioClient::IsFormatSupported", typed is_format_supported)),
        Slot::Api(api!(Winmm, "IAudioClient::GetMixFormat", typed get_mix_format, loads SoundMix)),
        Slot::Api(api!(Winmm, "IAudioClient::GetDevicePeriod", typed get_device_period)),
        Slot::Api(api!(Winmm, "IAudioClient::Start", typed start)),
        Slot::Api(api!(Winmm, "IAudioClient::Stop", typed stop)),
        Slot::Api(api!(Winmm, "IAudioClient::Reset", typed reset)),
        Slot::Api(api!(Winmm, "IAudioClient::SetEventHandle", typed set_event_handle)),
        Slot::Api(api!(Winmm, "IAudioClient::GetService", typed get_service)),
    ],
};

/// IAudioRenderClient。
pub static IAUDIORENDERCLIENT: Interface = Interface {
    module: crate::win::api::Dll::Winmm,
    name: "IAudioRenderClient",
    slots: &[
        Slot::Api(api!(Winmm, "IAudioRenderClient::QueryInterface", typed query_interface)),
        Slot::Api(api!(Winmm, "IAudioRenderClient::AddRef", typed add_ref)),
        Slot::Api(api!(Winmm, "IAudioRenderClient::Release", typed release)),
        Slot::Api(api!(Winmm, "IAudioRenderClient::GetBuffer", typed get_buffer)),
        Slot::Api(api!(Winmm, "IAudioRenderClient::ReleaseBuffer", typed release_buffer)),
    ],
};

/// クライアントと出力の面の、もう一つのポインタの IUnknown。
pub static IUNKNOWN: Interface = Interface {
    module: crate::win::api::Dll::Winmm,
    name: "IUnknown",
    slots: &[
        Slot::Api(api!(Winmm, "IUnknown::QueryInterface", typed query_interface)),
        Slot::Api(api!(Winmm, "IUnknown::AddRef", typed add_ref)),
        Slot::Api(api!(Winmm, "IUnknown::Release", typed release)),
    ],
};
