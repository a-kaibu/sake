//! 音の終端と WASAPI のインターフェイスの仮想関数の表。
//!
//! 並びは SDK の mmdeviceapi.h・propsys.h・audioclient.h の宣言の順で、guest/wasapi.h と同じ (試験 com_vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

use super::outside::{endpoints, listening};
use sake_winmm_core::wasapi::calls::{enumeration, properties, unknown, formats, streaming, render, control, prepare, events, shared, services, volumes, endpoint, listeners};
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// IMMDeviceEnumerator。
pub static IMMDEVICEENUMERATOR: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IMMDeviceEnumerator",
    slots: &[
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::QueryInterface", step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::AddRef", step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::Release", step(endpoints) unknown::Release)),
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::EnumAudioEndpoints", step(endpoints) enumeration::EnumAudioEndpoints)),
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::GetDefaultAudioEndpoint", step(endpoints) enumeration::GetDefaultAudioEndpoint)),
        Slot::Api(api!(Winmm, "IMMDeviceEnumerator::GetDevice", step(endpoints) enumeration::GetDevice)),
        Slot::Missing("IMMDeviceEnumerator::RegisterEndpointNotificationCallback"),
        Slot::Missing("IMMDeviceEnumerator::UnregisterEndpointNotificationCallback"),
    ],
};

/// IMMDeviceCollection。
pub static IMMDEVICECOLLECTION: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IMMDeviceCollection",
    slots: &[
        Slot::Api(api!(Winmm, "IMMDeviceCollection::QueryInterface", step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "IMMDeviceCollection::AddRef", step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "IMMDeviceCollection::Release", step(endpoints) unknown::Release)),
        Slot::Api(api!(Winmm, "IMMDeviceCollection::GetCount", step(endpoints) enumeration::GetCount)),
        Slot::Api(api!(Winmm, "IMMDeviceCollection::Item", step(endpoints) enumeration::Item)),
    ],
};

/// IMMDevice。
pub static IMMDEVICE: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IMMDevice",
    slots: &[
        Slot::Api(api!(Winmm, "IMMDevice::QueryInterface", step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "IMMDevice::AddRef", step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "IMMDevice::Release", step(endpoints) unknown::Release)),
        Slot::Api(api!(Winmm, "IMMDevice::Activate", step(endpoints) enumeration::Activate, loads SoundClient)),
        Slot::Api(api!(Winmm, "IMMDevice::OpenPropertyStore", step(endpoints) properties::OpenPropertyStore)),
        Slot::Api(api!(Winmm, "IMMDevice::GetId", step(endpoints) properties::GetId)),
        Slot::Api(api!(Winmm, "IMMDevice::GetState", step(endpoints) properties::GetState)),
    ],
};

/// IMMEndpoint。
pub static IMMENDPOINT: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IMMEndpoint",
    slots: &[
        Slot::Api(api!(Winmm, "IMMEndpoint::QueryInterface", step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "IMMEndpoint::AddRef", step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "IMMEndpoint::Release", step(endpoints) unknown::Release)),
        Slot::Api(api!(Winmm, "IMMEndpoint::GetDataFlow", step(endpoints) properties::GetDataFlow)),
    ],
};

/// IPropertyStore。
pub static IPROPERTYSTORE: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IPropertyStore",
    slots: &[
        Slot::Api(api!(Winmm, "IPropertyStore::QueryInterface", step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "IPropertyStore::AddRef", step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "IPropertyStore::Release", step(endpoints) unknown::Release)),
        Slot::Missing("IPropertyStore::GetCount"),
        Slot::Missing("IPropertyStore::GetAt"),
        Slot::Api(api!(Winmm, "IPropertyStore::GetValue", step(endpoints) properties::GetValue)),
        Slot::Missing("IPropertyStore::SetValue"),
        Slot::Missing("IPropertyStore::Commit"),
    ],
};

/// IAudioClient。
pub static IAUDIOCLIENT: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IAudioClient",
    slots: &[
        Slot::Api(api!(Winmm, "IAudioClient::QueryInterface", step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "IAudioClient::AddRef", step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "IAudioClient::Release", step(endpoints) unknown::Release)),
        Slot::Api(api!(Winmm, "IAudioClient::Initialize", step(endpoints) prepare::Initialize, loads SoundPrepare)),
        Slot::Api(api!(Winmm, "IAudioClient::GetBufferSize", step(endpoints) streaming::GetBufferSize)),
        Slot::Api(api!(Winmm, "IAudioClient::GetStreamLatency", step(endpoints) streaming::GetStreamLatency)),
        Slot::Api(api!(Winmm, "IAudioClient::GetCurrentPadding", step(endpoints) streaming::GetCurrentPadding)),
        Slot::Api(api!(Winmm, "IAudioClient::IsFormatSupported", step(endpoints) formats::IsFormatSupported)),
        Slot::Api(api!(Winmm, "IAudioClient::GetMixFormat", step(endpoints) formats::GetMixFormat, loads SoundMix)),
        Slot::Api(api!(Winmm, "IAudioClient::GetDevicePeriod", step(endpoints) formats::GetDevicePeriod)),
        Slot::Api(api!(Winmm, "IAudioClient::Start", step(endpoints) control::Start)),
        Slot::Api(api!(Winmm, "IAudioClient::Stop", step(endpoints) control::Stop)),
        Slot::Api(api!(Winmm, "IAudioClient::Reset", step(endpoints) streaming::Reset)),
        Slot::Api(api!(Winmm, "IAudioClient::SetEventHandle", step(listening) events::SetEventHandle)),
        Slot::Api(api!(Winmm, "IAudioClient::GetService", step(endpoints) control::GetService)),
        Slot::Api(api!(Winmm, "IAudioClient::IsOffloadCapable", step(endpoints) shared::IsOffloadCapable)),
        Slot::Api(api!(Winmm, "IAudioClient::SetClientProperties", step(endpoints) shared::SetClientProperties)),
        Slot::Api(api!(Winmm, "IAudioClient::GetBufferSizeLimits", step(endpoints) shared::GetBufferSizeLimits)),
        Slot::Api(api!(Winmm, "IAudioClient::GetSharedModeEnginePeriod", step(endpoints) shared::GetSharedModeEnginePeriod)),
        Slot::Api(api!(Winmm, "IAudioClient::GetCurrentSharedModeEnginePeriod", step(endpoints) shared::GetCurrentSharedModeEnginePeriod)),
        Slot::Api(api!(Winmm, "IAudioClient::InitializeSharedAudioStream", step(endpoints) shared::InitializeSharedAudioStream, loads SoundPrepare)),
    ],
};

/// IAudioRenderClient。
pub static IAUDIORENDERCLIENT: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IAudioRenderClient",
    slots: &[
        Slot::Api(api!(Winmm, "IAudioRenderClient::QueryInterface", step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "IAudioRenderClient::AddRef", step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "IAudioRenderClient::Release", step(endpoints) unknown::Release)),
        Slot::Api(api!(Winmm, "IAudioRenderClient::GetBuffer", step(endpoints) render::GetBuffer)),
        Slot::Api(api!(Winmm, "IAudioRenderClient::ReleaseBuffer", step(endpoints) render::ReleaseBuffer)),
    ],
};

/// IAudioClock。
pub static IAUDIOCLOCK: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IAudioClock",
    slots: &[
        Slot::Api(api!(Winmm, "IAudioClock::QueryInterface", step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "IAudioClock::AddRef", step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "IAudioClock::Release", step(endpoints) unknown::Release)),
        Slot::Api(api!(Winmm, "IAudioClock::GetFrequency", step(endpoints) services::GetFrequency)),
        Slot::Api(api!(Winmm, "IAudioClock::GetPosition", step(endpoints) services::GetPosition)),
        Slot::Api(api!(Winmm, "IAudioClock::GetCharacteristics", step(endpoints) services::GetCharacteristics)),
    ],
};

/// IAudioClock2。
pub static IAUDIOCLOCK2: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IAudioClock2",
    slots: &[
        Slot::Api(api!(Winmm, "IAudioClock2::QueryInterface", step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "IAudioClock2::AddRef", step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "IAudioClock2::Release", step(endpoints) unknown::Release)),
        Slot::Api(api!(Winmm, "IAudioClock2::GetDevicePosition", step(endpoints) services::GetDevicePosition)),
    ],
};

/// ISimpleAudioVolume。
pub static ISIMPLEAUDIOVOLUME: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "ISimpleAudioVolume",
    slots: &[
        Slot::Api(api!(Winmm, "ISimpleAudioVolume::QueryInterface", step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "ISimpleAudioVolume::AddRef", step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "ISimpleAudioVolume::Release", step(endpoints) unknown::Release)),
        Slot::Api(api!(Winmm, "ISimpleAudioVolume::SetMasterVolume", step(endpoints) volumes::SetMasterVolume)),
        Slot::Api(api!(Winmm, "ISimpleAudioVolume::GetMasterVolume", step(endpoints) volumes::GetMasterVolume)),
        Slot::Api(api!(Winmm, "ISimpleAudioVolume::SetMute", step(endpoints) volumes::SetMute)),
        Slot::Api(api!(Winmm, "ISimpleAudioVolume::GetMute", step(endpoints) volumes::GetMute)),
    ],
};

/// IAudioStreamVolume。
pub static IAUDIOSTREAMVOLUME: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IAudioStreamVolume",
    slots: &[
        Slot::Api(api!(Winmm, "IAudioStreamVolume::QueryInterface", step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "IAudioStreamVolume::AddRef", step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "IAudioStreamVolume::Release", step(endpoints) unknown::Release)),
        Slot::Api(api!(Winmm, "IAudioStreamVolume::GetChannelCount", step(endpoints) volumes::GetChannelCount)),
        Slot::Api(api!(Winmm, "IAudioStreamVolume::SetChannelVolume", step(endpoints) volumes::SetChannelVolume)),
        Slot::Api(api!(Winmm, "IAudioStreamVolume::GetChannelVolume", step(endpoints) volumes::GetChannelVolume)),
        Slot::Api(api!(Winmm, "IAudioStreamVolume::SetAllVolumes", step(endpoints) volumes::SetAllVolumes)),
        Slot::Api(api!(Winmm, "IAudioStreamVolume::GetAllVolumes", step(endpoints) volumes::GetAllVolumes)),
    ],
};

/// クライアントとそのサービスの、もう一つのポインタの IUnknown。
pub static IUNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IUnknown",
    slots: &[
        Slot::Api(api!(Winmm, "IUnknown::QueryInterface", step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "IUnknown::AddRef", step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "IUnknown::Release", step(endpoints) unknown::Release)),
    ],
};

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 13] = [
    &IMMDEVICEENUMERATOR,
    &IMMDEVICECOLLECTION,
    &IMMDEVICE,
    &IMMENDPOINT,
    &IPROPERTYSTORE,
    &IAUDIOCLIENT,
    &IAUDIORENDERCLIENT,
    &IAUDIOCLOCK,
    &IAUDIOCLOCK2,
    &ISIMPLEAUDIOVOLUME,
    &IAUDIOSTREAMVOLUME,
    &IAUDIOENDPOINTVOLUME,
    &IUNKNOWN,
];

/// IAudioEndpointVolume と IAudioEndpointVolumeEx (同じポインタ)。
pub static IAUDIOENDPOINTVOLUME: Interface = Interface {
    module: sake::win::api::Dll::Winmm,
    name: "IAudioEndpointVolume",
    slots: &[
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::QueryInterface", step(endpoints) unknown::QueryInterface)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::AddRef", step(endpoints) unknown::AddRef)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::Release", step(endpoints) unknown::Release)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::RegisterControlChangeNotify", step(endpoints) listeners::RegisterControlChangeNotify)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::UnregisterControlChangeNotify", step(endpoints) listeners::UnregisterControlChangeNotify)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::GetChannelCount", step(endpoints) endpoint::GetChannelCount)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::SetMasterVolumeLevel", step(endpoints) endpoint::SetMasterVolumeLevel)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::SetMasterVolumeLevelScalar", step(endpoints) endpoint::SetMasterVolumeLevelScalar)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::GetMasterVolumeLevel", step(endpoints) endpoint::GetMasterVolumeLevel)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::GetMasterVolumeLevelScalar", step(endpoints) endpoint::GetMasterVolumeLevelScalar)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::SetChannelVolumeLevel", step(endpoints) endpoint::SetChannelVolumeLevel)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::SetChannelVolumeLevelScalar", step(endpoints) endpoint::SetChannelVolumeLevelScalar)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::GetChannelVolumeLevel", step(endpoints) endpoint::GetChannelVolumeLevel)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::GetChannelVolumeLevelScalar", step(endpoints) endpoint::GetChannelVolumeLevelScalar)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::SetMute", step(endpoints) endpoint::SetMute)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::GetMute", step(endpoints) endpoint::GetMute)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::GetVolumeStepInfo", step(endpoints) endpoint::GetVolumeStepInfo)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::VolumeStepUp", step(endpoints) endpoint::VolumeStepUp)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::VolumeStepDown", step(endpoints) endpoint::VolumeStepDown)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::QueryHardwareSupport", step(endpoints) endpoint::QueryHardwareSupport)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::GetVolumeRange", step(endpoints) endpoint::GetVolumeRange)),
        Slot::Api(api!(Winmm, "IAudioEndpointVolume::GetVolumeRangeChannel", step(endpoints) endpoint::GetVolumeRangeChannel)),
    ],
};

#[cfg(test)]
mod tests {
    use sake::win::ole32::com::Interface;

    /// 音の終端のインターフェイスの表は、SDK の宣言を写したゲストのヘッダの順と同じ。
    #[test]
    fn com_vtables() {
        let tables = [&super::IMMDEVICEENUMERATOR, &super::IMMDEVICECOLLECTION, &super::IMMDEVICE, &super::IMMENDPOINT, &super::IPROPERTYSTORE, &super::IAUDIOCLIENT, &super::IAUDIORENDERCLIENT, &super::IAUDIOCLOCK, &super::IAUDIOCLOCK2, &super::ISIMPLEAUDIOVOLUME, &super::IAUDIOSTREAMVOLUME, &super::IUNKNOWN].map(Interface::methods);
        sake_testkit::vtable::same_order(include_str!("../../../../guest/wasapi.h"), &tables);
    }
}
