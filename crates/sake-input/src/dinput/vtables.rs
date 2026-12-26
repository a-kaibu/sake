//! dinput.dll のインターフェイスの仮想関数の表。並びは DirectX 7 SDK の dinput.h の IDirectInput7・IDirectInputDevice7 の宣言の順。
//!
//! 古い版の表は新しい版の表の頭と同じなので、三つの版の照会が一つのポインタを返す (Windows 実機 guest/dinput5.golden)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

use sake::win::api::api;
use crate::dinput8::enumerate::{enum_devices, enum_objects, get_device_info, get_object_info};
use crate::dinput8::api::{acquire, add_ref, create_device, create_device_ex, get_capabilities, get_device_data, get_device_state, get_property, poll, query_interface, release, set_cooperative_level, set_data_format, set_event_notification, set_property, unacquire};
use sake::win::ole32::com::{Interface, Slot};

/// IDirectInput7A (と古い版の IDirectInputA・IDirectInput2A)。
pub static IDIRECTINPUTA: Interface = Interface {
    module: sake::win::api::Dll::Dinput,
    name: "IDirectInputA",
    slots: &[
        Slot::Api(api!(Dinput, "IDirectInput::QueryInterface", query_interface)),
        Slot::Api(api!(Dinput, "IDirectInput::AddRef", add_ref)),
        Slot::Api(api!(Dinput, "IDirectInput::Release", release)),
        Slot::Api(api!(Dinput, "IDirectInput::CreateDevice", create_device)),
        Slot::Api(api!(Dinput, "IDirectInput::EnumDevices", enum_devices)),
        Slot::Missing("IDirectInputA::GetDeviceStatus"),
        Slot::Missing("IDirectInputA::RunControlPanel"),
        Slot::Missing("IDirectInputA::Initialize"),
        Slot::Missing("IDirectInputA::FindDevice"),
        Slot::Api(api!(Dinput, "IDirectInput7::CreateDeviceEx", create_device_ex)),
    ],
};

/// IDirectInput7W (と古い版の IDirectInputW・IDirectInput2W)。
pub static IDIRECTINPUTW: Interface = Interface {
    module: sake::win::api::Dll::Dinput,
    name: "IDirectInputW",
    slots: &[
        Slot::Api(api!(Dinput, "IDirectInput::QueryInterface", query_interface)),
        Slot::Api(api!(Dinput, "IDirectInput::AddRef", add_ref)),
        Slot::Api(api!(Dinput, "IDirectInput::Release", release)),
        Slot::Api(api!(Dinput, "IDirectInput::CreateDevice", create_device)),
        Slot::Api(api!(Dinput, "IDirectInput::EnumDevices", enum_devices)),
        Slot::Missing("IDirectInputW::GetDeviceStatus"),
        Slot::Missing("IDirectInputW::RunControlPanel"),
        Slot::Missing("IDirectInputW::Initialize"),
        Slot::Missing("IDirectInputW::FindDevice"),
        Slot::Api(api!(Dinput, "IDirectInput7::CreateDeviceEx", create_device_ex)),
    ],
};

/// IDirectInput の IUnknown。
pub static IDIRECTINPUT_UNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::Dinput,
    name: "IDirectInputUnknown",
    slots: &[
        Slot::Api(api!(Dinput, "IDirectInput::QueryInterface", query_interface)),
        Slot::Api(api!(Dinput, "IDirectInput::AddRef", add_ref)),
        Slot::Api(api!(Dinput, "IDirectInput::Release", release)),
    ],
};

/// IDirectInputDevice7A (と古い版の IDirectInputDeviceA・IDirectInputDevice2A)。
pub static IDIRECTINPUTDEVICEA: Interface = Interface {
    module: sake::win::api::Dll::Dinput,
    name: "IDirectInputDeviceA",
    slots: &[
        Slot::Api(api!(Dinput, "IDirectInputDevice::QueryInterface", query_interface)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::AddRef", add_ref)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Release", release)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetCapabilities", get_capabilities)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::EnumObjects", enum_objects)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetProperty", get_property)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SetProperty", set_property)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Acquire", acquire)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Unacquire", unacquire)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetDeviceState", get_device_state)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetDeviceData", get_device_data)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SetDataFormat", set_data_format)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SetEventNotification", set_event_notification)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SetCooperativeLevel", set_cooperative_level)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetObjectInfo", get_object_info)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetDeviceInfo", get_device_info)),
        Slot::Missing("IDirectInputDeviceA::RunControlPanel"),
        Slot::Missing("IDirectInputDeviceA::Initialize"),
        Slot::Missing("IDirectInputDeviceA::CreateEffect"),
        Slot::Missing("IDirectInputDeviceA::EnumEffects"),
        Slot::Missing("IDirectInputDeviceA::GetEffectInfo"),
        Slot::Missing("IDirectInputDeviceA::GetForceFeedbackState"),
        Slot::Missing("IDirectInputDeviceA::SendForceFeedbackCommand"),
        Slot::Missing("IDirectInputDeviceA::EnumCreatedEffectObjects"),
        Slot::Missing("IDirectInputDeviceA::Escape"),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Poll", poll)),
        Slot::Missing("IDirectInputDeviceA::SendDeviceData"),
        Slot::Missing("IDirectInputDeviceA::EnumEffectsInFile"),
        Slot::Missing("IDirectInputDeviceA::WriteEffectToFile"),
    ],
};

/// IDirectInputDevice7W (と古い版の IDirectInputDeviceW・IDirectInputDevice2W)。
pub static IDIRECTINPUTDEVICEW: Interface = Interface {
    module: sake::win::api::Dll::Dinput,
    name: "IDirectInputDeviceW",
    slots: &[
        Slot::Api(api!(Dinput, "IDirectInputDevice::QueryInterface", query_interface)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::AddRef", add_ref)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Release", release)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetCapabilities", get_capabilities)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::EnumObjects", enum_objects)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetProperty", get_property)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SetProperty", set_property)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Acquire", acquire)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Unacquire", unacquire)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetDeviceState", get_device_state)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetDeviceData", get_device_data)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SetDataFormat", set_data_format)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SetEventNotification", set_event_notification)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SetCooperativeLevel", set_cooperative_level)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetObjectInfo", get_object_info)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetDeviceInfo", get_device_info)),
        Slot::Missing("IDirectInputDeviceW::RunControlPanel"),
        Slot::Missing("IDirectInputDeviceW::Initialize"),
        Slot::Missing("IDirectInputDeviceW::CreateEffect"),
        Slot::Missing("IDirectInputDeviceW::EnumEffects"),
        Slot::Missing("IDirectInputDeviceW::GetEffectInfo"),
        Slot::Missing("IDirectInputDeviceW::GetForceFeedbackState"),
        Slot::Missing("IDirectInputDeviceW::SendForceFeedbackCommand"),
        Slot::Missing("IDirectInputDeviceW::EnumCreatedEffectObjects"),
        Slot::Missing("IDirectInputDeviceW::Escape"),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Poll", poll)),
        Slot::Missing("IDirectInputDeviceW::SendDeviceData"),
        Slot::Missing("IDirectInputDeviceW::EnumEffectsInFile"),
        Slot::Missing("IDirectInputDeviceW::WriteEffectToFile"),
    ],
};

/// IDirectInputDevice の IUnknown。
pub static IDIRECTINPUTDEVICE_UNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::Dinput,
    name: "IDirectInputDeviceUnknown",
    slots: &[
        Slot::Api(api!(Dinput, "IDirectInputDevice::QueryInterface", query_interface)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::AddRef", add_ref)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Release", release)),
    ],
};

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 6] = [
    &IDIRECTINPUTA,
    &IDIRECTINPUTW,
    &IDIRECTINPUT_UNKNOWN,
    &IDIRECTINPUTDEVICEA,
    &IDIRECTINPUTDEVICEW,
    &IDIRECTINPUTDEVICE_UNKNOWN,
];
