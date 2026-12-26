//! インターフェイスの仮想関数の表。並びは DirectX 9 SDK の dinput.h (DIRECTINPUT_VERSION 0x0800) の宣言の順。
//!
//! A と W の表は別のポインタに結び付く (Windows 実機 guest/dinput8.golden の *.query.w)。文字を受け渡さない方法は A と W で同じ
//! 処理を指す。実装していない方法は、呼ばれたら実装していない import として止まる。

use super::enumerate::{enum_devices, enum_objects, get_device_info, get_object_info};
use super::api::{acquire, add_ref, create_device, get_capabilities, get_device_data, get_device_state, get_property, poll, query_interface, release, set_cooperative_level, set_data_format, set_event_notification, set_property, unacquire};
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// IDirectInput8A。
pub static IDIRECTINPUT8A: Interface = Interface {
    module: sake::win::api::Dll::Dinput8,
    name: "IDirectInput8A",
    slots: &[
        Slot::Api(api!(Dinput8, "IDirectInput8::QueryInterface", query_interface)),
        Slot::Api(api!(Dinput8, "IDirectInput8::AddRef", add_ref)),
        Slot::Api(api!(Dinput8, "IDirectInput8::Release", release)),
        Slot::Api(api!(Dinput8, "IDirectInput8::CreateDevice", create_device)),
        Slot::Api(api!(Dinput8, "IDirectInput8::EnumDevices", enum_devices)),
        Slot::Missing("IDirectInput8A::GetDeviceStatus"),
        Slot::Missing("IDirectInput8A::RunControlPanel"),
        Slot::Missing("IDirectInput8A::Initialize"),
        Slot::Missing("IDirectInput8A::FindDevice"),
        Slot::Missing("IDirectInput8A::EnumDevicesBySemantics"),
        Slot::Missing("IDirectInput8A::ConfigureDevices"),
    ],
};

/// IDirectInput8W。
pub static IDIRECTINPUT8W: Interface = Interface {
    module: sake::win::api::Dll::Dinput8,
    name: "IDirectInput8W",
    slots: &[
        Slot::Api(api!(Dinput8, "IDirectInput8::QueryInterface", query_interface)),
        Slot::Api(api!(Dinput8, "IDirectInput8::AddRef", add_ref)),
        Slot::Api(api!(Dinput8, "IDirectInput8::Release", release)),
        Slot::Api(api!(Dinput8, "IDirectInput8::CreateDevice", create_device)),
        Slot::Api(api!(Dinput8, "IDirectInput8::EnumDevices", enum_devices)),
        Slot::Missing("IDirectInput8W::GetDeviceStatus"),
        Slot::Missing("IDirectInput8W::RunControlPanel"),
        Slot::Missing("IDirectInput8W::Initialize"),
        Slot::Missing("IDirectInput8W::FindDevice"),
        Slot::Missing("IDirectInput8W::EnumDevicesBySemantics"),
        Slot::Missing("IDirectInput8W::ConfigureDevices"),
    ],
};

/// IDirectInput8 の IUnknown。
pub static IDIRECTINPUT8_UNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::Dinput8,
    name: "IDirectInput8Unknown",
    slots: &[
        Slot::Api(api!(Dinput8, "IDirectInput8::QueryInterface", query_interface)),
        Slot::Api(api!(Dinput8, "IDirectInput8::AddRef", add_ref)),
        Slot::Api(api!(Dinput8, "IDirectInput8::Release", release)),
    ],
};

/// IDirectInputDevice8A。
pub static IDIRECTINPUTDEVICE8A: Interface = Interface {
    module: sake::win::api::Dll::Dinput8,
    name: "IDirectInputDevice8A",
    slots: &[
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::QueryInterface", query_interface)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::AddRef", add_ref)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Release", release)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetCapabilities", get_capabilities)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::EnumObjects", enum_objects)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetProperty", get_property)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetProperty", set_property)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Acquire", acquire)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Unacquire", unacquire)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetDeviceState", get_device_state)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetDeviceData", get_device_data)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetDataFormat", set_data_format)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetEventNotification", set_event_notification)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetCooperativeLevel", set_cooperative_level)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetObjectInfo", get_object_info)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetDeviceInfo", get_device_info)),
        Slot::Missing("IDirectInputDevice8A::RunControlPanel"),
        Slot::Missing("IDirectInputDevice8A::Initialize"),
        Slot::Missing("IDirectInputDevice8A::CreateEffect"),
        Slot::Missing("IDirectInputDevice8A::EnumEffects"),
        Slot::Missing("IDirectInputDevice8A::GetEffectInfo"),
        Slot::Missing("IDirectInputDevice8A::GetForceFeedbackState"),
        Slot::Missing("IDirectInputDevice8A::SendForceFeedbackCommand"),
        Slot::Missing("IDirectInputDevice8A::EnumCreatedEffectObjects"),
        Slot::Missing("IDirectInputDevice8A::Escape"),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Poll", poll)),
        Slot::Missing("IDirectInputDevice8A::SendDeviceData"),
        Slot::Missing("IDirectInputDevice8A::EnumEffectsInFile"),
        Slot::Missing("IDirectInputDevice8A::WriteEffectToFile"),
        Slot::Missing("IDirectInputDevice8A::BuildActionMap"),
        Slot::Missing("IDirectInputDevice8A::SetActionMap"),
        Slot::Missing("IDirectInputDevice8A::GetImageInfo"),
    ],
};

/// IDirectInputDevice8W。
pub static IDIRECTINPUTDEVICE8W: Interface = Interface {
    module: sake::win::api::Dll::Dinput8,
    name: "IDirectInputDevice8W",
    slots: &[
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::QueryInterface", query_interface)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::AddRef", add_ref)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Release", release)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetCapabilities", get_capabilities)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::EnumObjects", enum_objects)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetProperty", get_property)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetProperty", set_property)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Acquire", acquire)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Unacquire", unacquire)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetDeviceState", get_device_state)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetDeviceData", get_device_data)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetDataFormat", set_data_format)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetEventNotification", set_event_notification)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetCooperativeLevel", set_cooperative_level)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetObjectInfo", get_object_info)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetDeviceInfo", get_device_info)),
        Slot::Missing("IDirectInputDevice8W::RunControlPanel"),
        Slot::Missing("IDirectInputDevice8W::Initialize"),
        Slot::Missing("IDirectInputDevice8W::CreateEffect"),
        Slot::Missing("IDirectInputDevice8W::EnumEffects"),
        Slot::Missing("IDirectInputDevice8W::GetEffectInfo"),
        Slot::Missing("IDirectInputDevice8W::GetForceFeedbackState"),
        Slot::Missing("IDirectInputDevice8W::SendForceFeedbackCommand"),
        Slot::Missing("IDirectInputDevice8W::EnumCreatedEffectObjects"),
        Slot::Missing("IDirectInputDevice8W::Escape"),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Poll", poll)),
        Slot::Missing("IDirectInputDevice8W::SendDeviceData"),
        Slot::Missing("IDirectInputDevice8W::EnumEffectsInFile"),
        Slot::Missing("IDirectInputDevice8W::WriteEffectToFile"),
        Slot::Missing("IDirectInputDevice8W::BuildActionMap"),
        Slot::Missing("IDirectInputDevice8W::SetActionMap"),
        Slot::Missing("IDirectInputDevice8W::GetImageInfo"),
    ],
};

/// IDirectInputDevice8 の IUnknown。
pub static IDIRECTINPUTDEVICE8_UNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::Dinput8,
    name: "IDirectInputDevice8Unknown",
    slots: &[
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::QueryInterface", query_interface)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::AddRef", add_ref)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Release", release)),
    ],
};

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 6] = [
    &IDIRECTINPUT8A,
    &IDIRECTINPUT8W,
    &IDIRECTINPUT8_UNKNOWN,
    &IDIRECTINPUTDEVICE8A,
    &IDIRECTINPUTDEVICE8W,
    &IDIRECTINPUTDEVICE8_UNKNOWN,
];
