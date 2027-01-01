//! 音の終端と WASAPI のインターフェイスの仮想関数の表。
//!
//! 並びは SDK の mmdeviceapi.h・propsys.h・audioclient.h の宣言の順で、guest/wasapi.h と同じ (試験 com_vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

use super::outside::{endpoints, listening};
use sake_winmm_core::wasapi::calls::{enumeration, properties, unknown, formats, streaming, render, control, prepare, events, shared};
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// IMMDeviceEnumerator。
pub static IMMDEVICEENUMERATOR: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IMMDeviceEnumerator",
    slots: &[
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::QueryInterface", narrow step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::AddRef", narrow step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::Release", narrow step(endpoints) unknown::Release)),
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::EnumAudioEndpoints", narrow step(endpoints) enumeration::EnumAudioEndpoints)),
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::GetDefaultAudioEndpoint", narrow step(endpoints) enumeration::GetDefaultAudioEndpoint)),
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::GetDevice", narrow step(endpoints) enumeration::GetDevice)),
        Slot::Missing("IMMDeviceEnumerator::RegisterEndpointNotificationCallback"),
        Slot::Missing("IMMDeviceEnumerator::UnregisterEndpointNotificationCallback"),
    ],
};

/// IMMDeviceCollection。
pub static IMMDEVICECOLLECTION: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IMMDeviceCollection",
    slots: &[
        Slot::Api(api!(Winmm, "IMMDeviceCollection::QueryInterface", narrow step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "IMMDeviceCollection::AddRef", narrow step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "IMMDeviceCollection::Release", narrow step(endpoints) unknown::Release)),
        Slot::Api(api!(Winmm, "IMMDeviceCollection::GetCount", narrow step(endpoints) enumeration::GetCount)),
        Slot::Api(api!(Winmm, "IMMDeviceCollection::Item", narrow step(endpoints) enumeration::Item)),
    ],
};

/// IMMDevice。
pub static IMMDEVICE: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IMMDevice",
    slots: &[
        Slot::Api(api!(Winmm, "IMMDevice::QueryInterface", narrow step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "IMMDevice::AddRef", narrow step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "IMMDevice::Release", narrow step(endpoints) unknown::Release)),
        Slot::Api(api!(Winmm, "IMMDevice::Activate", narrow step(endpoints) enumeration::Activate, loads SoundClient)),
        Slot::Api(api!(Winmm, "IMMDevice::OpenPropertyStore", narrow step(endpoints) properties::OpenPropertyStore)),
        Slot::Api(api!(Winmm, "IMMDevice::GetId", narrow step(endpoints) properties::GetId)),
        Slot::Api(api!(Winmm, "IMMDevice::GetState", narrow step(endpoints) properties::GetState)),
    ],
};

/// IMMEndpoint。
pub static IMMENDPOINT: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IMMEndpoint",
    slots: &[
        Slot::Api(api!(Winmm, "IMMEndpoint::QueryInterface", narrow step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "IMMEndpoint::AddRef", narrow step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "IMMEndpoint::Release", narrow step(endpoints) unknown::Release)),
        Slot::Api(api!(Winmm, "IMMEndpoint::GetDataFlow", narrow step(endpoints) properties::GetDataFlow)),
    ],
};

/// IPropertyStore。
pub static IPROPERTYSTORE: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IPropertyStore",
    slots: &[
        Slot::Api(api!(Winmm, "IPropertyStore::QueryInterface", narrow step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "IPropertyStore::AddRef", narrow step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "IPropertyStore::Release", narrow step(endpoints) unknown::Release)),
        Slot::Missing("IPropertyStore::GetCount"),
        Slot::Missing("IPropertyStore::GetAt"),
        Slot::Api(api!(Winmm, "IPropertyStore::GetValue", narrow step(endpoints) properties::GetValue)),
        Slot::Missing("IPropertyStore::SetValue"),
        Slot::Missing("IPropertyStore::Commit"),
    ],
};

/// IAudioClient。
pub static IAUDIOCLIENT: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IAudioClient",
    slots: &[
        Slot::Api(api!(Winmm, "IAudioClient::QueryInterface", narrow step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "IAudioClient::AddRef", narrow step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "IAudioClient::Release", narrow step(endpoints) unknown::Release)),
        Slot::Api(api!(Winmm, "IAudioClient::Initialize", narrow step(endpoints) prepare::Initialize, loads SoundPrepare)),
        Slot::Api(api!(Winmm, "IAudioClient::GetBufferSize", narrow step(endpoints) streaming::GetBufferSize)),
        Slot::Api(api!(Winmm, "IAudioClient::GetStreamLatency", narrow step(endpoints) streaming::GetStreamLatency)),
        Slot::Api(api!(Winmm, "IAudioClient::GetCurrentPadding", narrow step(endpoints) streaming::GetCurrentPadding)),
        Slot::Api(api!(Winmm, "IAudioClient::IsFormatSupported", narrow step(endpoints) formats::IsFormatSupported)),
        Slot::Api(api!(Winmm, "IAudioClient::GetMixFormat", narrow step(endpoints) formats::GetMixFormat, loads SoundMix)),
        Slot::Api(api!(Winmm, "IAudioClient::GetDevicePeriod", narrow step(endpoints) formats::GetDevicePeriod)),
        Slot::Api(api!(Winmm, "IAudioClient::Start", narrow step(endpoints) control::Start)),
        Slot::Api(api!(Winmm, "IAudioClient::Stop", narrow step(endpoints) control::Stop)),
        Slot::Api(api!(Winmm, "IAudioClient::Reset", narrow step(endpoints) streaming::Reset)),
        Slot::Api(api!(Winmm, "IAudioClient::SetEventHandle", narrow step(listening) events::SetEventHandle)),
        Slot::Api(api!(Winmm, "IAudioClient::GetService", narrow step(endpoints) control::GetService)),
        Slot::Api(api!(Winmm, "IAudioClient::IsOffloadCapable", narrow step(endpoints) shared::IsOffloadCapable)),
        Slot::Api(api!(Winmm, "IAudioClient::SetClientProperties", narrow step(endpoints) shared::SetClientProperties)),
        Slot::Api(api!(Winmm, "IAudioClient::GetBufferSizeLimits", narrow step(endpoints) shared::GetBufferSizeLimits)),
        Slot::Api(api!(Winmm, "IAudioClient::GetSharedModeEnginePeriod", narrow step(endpoints) shared::GetSharedModeEnginePeriod)),
        Slot::Api(api!(Winmm, "IAudioClient::GetCurrentSharedModeEnginePeriod", narrow step(endpoints) shared::GetCurrentSharedModeEnginePeriod)),
        Slot::Api(api!(Winmm, "IAudioClient::InitializeSharedAudioStream", narrow step(endpoints) shared::InitializeSharedAudioStream, loads SoundPrepare)),
    ],
};

/// IAudioRenderClient。
pub static IAUDIORENDERCLIENT: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IAudioRenderClient",
    slots: &[
        Slot::Api(api!(Winmm, "IAudioRenderClient::QueryInterface", narrow step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "IAudioRenderClient::AddRef", narrow step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "IAudioRenderClient::Release", narrow step(endpoints) unknown::Release)),
        Slot::Api(api!(Winmm, "IAudioRenderClient::GetBuffer", narrow step(endpoints) render::GetBuffer)),
        Slot::Api(api!(Winmm, "IAudioRenderClient::ReleaseBuffer", narrow step(endpoints) render::ReleaseBuffer)),
    ],
};

/// クライアントと出力の面の、もう一つのポインタの IUnknown。
pub static IUNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IUnknown",
    slots: &[
        Slot::Api(api!(Winmm, "IUnknown::QueryInterface", narrow step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "IUnknown::AddRef", narrow step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "IUnknown::Release", narrow step(endpoints) unknown::Release)),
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
