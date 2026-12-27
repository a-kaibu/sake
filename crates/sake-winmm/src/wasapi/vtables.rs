//! 音の終端と WASAPI のインターフェイスの仮想関数の表。
//!
//! 並びは SDK の mmdeviceapi.h・propsys.h・audioclient.h の宣言の順で、guest/wasapi.h と同じ (試験 com_vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

use super::client::{get_buffer, get_buffer_size, get_current_padding, get_device_period, get_mix_format, get_service, get_stream_latency, initialize, is_format_supported, release_buffer, reset, start, stop};
use super::device::{activate, enum_audio_endpoints, get_count, get_data_flow, get_default_audio_endpoint, get_device, get_id, get_state, get_value, item, open_property_store};
use super::pacer::set_event_handle;
use super::{add_ref, query_interface, release};
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// IMMDeviceEnumerator。
pub static IMMDEVICEENUMERATOR: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IMMDeviceEnumerator",
    slots: &[
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::QueryInterface", query_interface)),
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::AddRef", add_ref)),
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::Release", release)),
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::EnumAudioEndpoints", enum_audio_endpoints)),
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::GetDefaultAudioEndpoint", get_default_audio_endpoint)),
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::GetDevice", get_device)),
        Slot::Missing("IMMDeviceEnumerator::RegisterEndpointNotificationCallback"),
        Slot::Missing("IMMDeviceEnumerator::UnregisterEndpointNotificationCallback"),
    ],
};

/// IMMDeviceCollection。
pub static IMMDEVICECOLLECTION: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IMMDeviceCollection",
    slots: &[
        Slot::Api(api!(Winmm, "IMMDeviceCollection::QueryInterface", query_interface)),
        Slot::Api(api!(Winmm, "IMMDeviceCollection::AddRef", add_ref)),
        Slot::Api(api!(Winmm, "IMMDeviceCollection::Release", release)),
        Slot::Api(api!(Winmm, "IMMDeviceCollection::GetCount", get_count)),
        Slot::Api(api!(Winmm, "IMMDeviceCollection::Item", item)),
    ],
};

/// IMMDevice。
pub static IMMDEVICE: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IMMDevice",
    slots: &[
        Slot::Api(api!(Winmm, "IMMDevice::QueryInterface", query_interface)),
        Slot::Api(api!(Winmm, "IMMDevice::AddRef", add_ref)),
        Slot::Api(api!(Winmm, "IMMDevice::Release", release)),
        Slot::Api(api!(Winmm, "IMMDevice::Activate", activate, loads SoundClient)),
        Slot::Api(api!(Winmm, "IMMDevice::OpenPropertyStore", open_property_store)),
        Slot::Api(api!(Winmm, "IMMDevice::GetId", get_id)),
        Slot::Api(api!(Winmm, "IMMDevice::GetState", get_state)),
    ],
};

/// IMMEndpoint。
pub static IMMENDPOINT: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IMMEndpoint",
    slots: &[
        Slot::Api(api!(Winmm, "IMMEndpoint::QueryInterface", query_interface)),
        Slot::Api(api!(Winmm, "IMMEndpoint::AddRef", add_ref)),
        Slot::Api(api!(Winmm, "IMMEndpoint::Release", release)),
        Slot::Api(api!(Winmm, "IMMEndpoint::GetDataFlow", get_data_flow)),
    ],
};

/// IPropertyStore。
pub static IPROPERTYSTORE: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IPropertyStore",
    slots: &[
        Slot::Api(api!(Winmm, "IPropertyStore::QueryInterface", query_interface)),
        Slot::Api(api!(Winmm, "IPropertyStore::AddRef", add_ref)),
        Slot::Api(api!(Winmm, "IPropertyStore::Release", release)),
        Slot::Missing("IPropertyStore::GetCount"),
        Slot::Missing("IPropertyStore::GetAt"),
        Slot::Api(api!(Winmm, "IPropertyStore::GetValue", get_value)),
        Slot::Missing("IPropertyStore::SetValue"),
        Slot::Missing("IPropertyStore::Commit"),
    ],
};

/// IAudioClient。
pub static IAUDIOCLIENT: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IAudioClient",
    slots: &[
        Slot::Api(api!(Winmm, "IAudioClient::QueryInterface", query_interface)),
        Slot::Api(api!(Winmm, "IAudioClient::AddRef", add_ref)),
        Slot::Api(api!(Winmm, "IAudioClient::Release", release)),
        Slot::Api(api!(Winmm, "IAudioClient::Initialize", initialize, loads SoundPrepare)),
        Slot::Api(api!(Winmm, "IAudioClient::GetBufferSize", get_buffer_size)),
        Slot::Api(api!(Winmm, "IAudioClient::GetStreamLatency", get_stream_latency)),
        Slot::Api(api!(Winmm, "IAudioClient::GetCurrentPadding", get_current_padding)),
        Slot::Api(api!(Winmm, "IAudioClient::IsFormatSupported", is_format_supported)),
        Slot::Api(api!(Winmm, "IAudioClient::GetMixFormat", get_mix_format, loads SoundMix)),
        Slot::Api(api!(Winmm, "IAudioClient::GetDevicePeriod", get_device_period)),
        Slot::Api(api!(Winmm, "IAudioClient::Start", start)),
        Slot::Api(api!(Winmm, "IAudioClient::Stop", stop)),
        Slot::Api(api!(Winmm, "IAudioClient::Reset", reset)),
        Slot::Api(api!(Winmm, "IAudioClient::SetEventHandle", set_event_handle)),
        Slot::Api(api!(Winmm, "IAudioClient::GetService", get_service)),
    ],
};

/// IAudioRenderClient。
pub static IAUDIORENDERCLIENT: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IAudioRenderClient",
    slots: &[
        Slot::Api(api!(Winmm, "IAudioRenderClient::QueryInterface", query_interface)),
        Slot::Api(api!(Winmm, "IAudioRenderClient::AddRef", add_ref)),
        Slot::Api(api!(Winmm, "IAudioRenderClient::Release", release)),
        Slot::Api(api!(Winmm, "IAudioRenderClient::GetBuffer", get_buffer)),
        Slot::Api(api!(Winmm, "IAudioRenderClient::ReleaseBuffer", release_buffer)),
    ],
};

/// クライアントと出力の面の、もう一つのポインタの IUnknown。
pub static IUNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IUnknown",
    slots: &[
        Slot::Api(api!(Winmm, "IUnknown::QueryInterface", query_interface)),
        Slot::Api(api!(Winmm, "IUnknown::AddRef", add_ref)),
        Slot::Api(api!(Winmm, "IUnknown::Release", release)),
    ],
};

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 8] = [
    &IMMDEVICEENUMERATOR,
    &IMMDEVICECOLLECTION,
    &IMMDEVICE,
    &IMMENDPOINT,
    &IPROPERTYSTORE,
    &IAUDIOCLIENT,
    &IAUDIORENDERCLIENT,
    &IUNKNOWN,
];

#[cfg(test)]
mod tests {
    use sake::win::ole32::com::Interface;

    /// 音の終端のインターフェイスの表は、SDK の宣言を写したゲストのヘッダの順と同じ。
    #[test]
    fn com_vtables() {
        let tables = [&super::IMMDEVICEENUMERATOR, &super::IMMDEVICECOLLECTION, &super::IMMDEVICE, &super::IMMENDPOINT, &super::IPROPERTYSTORE, &super::IAUDIOCLIENT, &super::IAUDIORENDERCLIENT, &super::IUNKNOWN].map(Interface::methods);
        sake_testkit::vtable::same_order(include_str!("../../../../guest/wasapi.h"), &tables);
    }
}
