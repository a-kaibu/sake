//! dinput.dll のインターフェイスの仮想関数の表。並びは DirectX 7 SDK の dinput.h の IDirectInput7・IDirectInputDevice7 の宣言の順。
//!
//! 古い版の表は新しい版の表の頭と同じなので、三つの版の照会が一つのポインタを返す (Windows 実機 guest/dinput5.golden)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

use crate::win::api::{Api, api};
use crate::win::dinput8::api::{acquire, add_ref, create_device, create_device_ex, enum_devices, get_device_state, query_interface, release, set_cooperative_level, set_data_format, unacquire};
use crate::win::ole32::com::{Interface, Slot};

/// IDirectInput7A (と古い版の IDirectInputA・IDirectInput2A)。
pub static IDIRECTINPUTA: Interface = Interface {
    module: crate::win::api::Dll::Dinput,
    name: "IDirectInputA",
    slots: &[
        Slot::Api(api!(Dinput, "IDirectInput::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dinput, "IDirectInput::AddRef", typed add_ref)),
        Slot::Api(api!(Dinput, "IDirectInput::Release", typed release)),
        Slot::Api(api!(Dinput, "IDirectInput::CreateDevice", typed create_device)),
        Slot::Api(api!(Dinput, "IDirectInput::EnumDevices", typed enum_devices)),
        Slot::Missing("IDirectInputA::GetDeviceStatus"),
        Slot::Missing("IDirectInputA::RunControlPanel"),
        Slot::Missing("IDirectInputA::Initialize"),
        Slot::Missing("IDirectInputA::FindDevice"),
        Slot::Api(api!(Dinput, "IDirectInput7::CreateDeviceEx", typed create_device_ex)),
    ],
};

/// IDirectInput7W (と古い版の IDirectInputW・IDirectInput2W)。
pub static IDIRECTINPUTW: Interface = Interface {
    module: crate::win::api::Dll::Dinput,
    name: "IDirectInputW",
    slots: &[
        Slot::Api(api!(Dinput, "IDirectInput::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dinput, "IDirectInput::AddRef", typed add_ref)),
        Slot::Api(api!(Dinput, "IDirectInput::Release", typed release)),
        Slot::Api(api!(Dinput, "IDirectInput::CreateDevice", typed create_device)),
        Slot::Missing("IDirectInputW::EnumDevices"),
        Slot::Missing("IDirectInputW::GetDeviceStatus"),
        Slot::Missing("IDirectInputW::RunControlPanel"),
        Slot::Missing("IDirectInputW::Initialize"),
        Slot::Missing("IDirectInputW::FindDevice"),
        Slot::Api(api!(Dinput, "IDirectInput7::CreateDeviceEx", typed create_device_ex)),
    ],
};

/// IDirectInput の IUnknown。
pub static IDIRECTINPUT_UNKNOWN: Interface = Interface {
    module: crate::win::api::Dll::Dinput,
    name: "IDirectInputUnknown",
    slots: &[
        Slot::Api(api!(Dinput, "IDirectInput::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dinput, "IDirectInput::AddRef", typed add_ref)),
        Slot::Api(api!(Dinput, "IDirectInput::Release", typed release)),
    ],
};

/// IDirectInputDevice7A (と古い版の IDirectInputDeviceA・IDirectInputDevice2A)。
pub static IDIRECTINPUTDEVICEA: Interface = Interface {
    module: crate::win::api::Dll::Dinput,
    name: "IDirectInputDeviceA",
    slots: &[
        Slot::Api(api!(Dinput, "IDirectInputDevice::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::AddRef", typed add_ref)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Release", typed release)),
        Slot::Missing("IDirectInputDeviceA::GetCapabilities"),
        Slot::Missing("IDirectInputDeviceA::EnumObjects"),
        Slot::Missing("IDirectInputDeviceA::GetProperty"),
        Slot::Missing("IDirectInputDeviceA::SetProperty"),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Acquire", typed acquire)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Unacquire", typed unacquire)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetDeviceState", typed get_device_state)),
        Slot::Missing("IDirectInputDeviceA::GetDeviceData"),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SetDataFormat", typed set_data_format)),
        Slot::Missing("IDirectInputDeviceA::SetEventNotification"),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SetCooperativeLevel", typed set_cooperative_level)),
        Slot::Missing("IDirectInputDeviceA::GetObjectInfo"),
        Slot::Missing("IDirectInputDeviceA::GetDeviceInfo"),
        Slot::Missing("IDirectInputDeviceA::RunControlPanel"),
        Slot::Missing("IDirectInputDeviceA::Initialize"),
        Slot::Missing("IDirectInputDeviceA::CreateEffect"),
        Slot::Missing("IDirectInputDeviceA::EnumEffects"),
        Slot::Missing("IDirectInputDeviceA::GetEffectInfo"),
        Slot::Missing("IDirectInputDeviceA::GetForceFeedbackState"),
        Slot::Missing("IDirectInputDeviceA::SendForceFeedbackCommand"),
        Slot::Missing("IDirectInputDeviceA::EnumCreatedEffectObjects"),
        Slot::Missing("IDirectInputDeviceA::Escape"),
        Slot::Missing("IDirectInputDeviceA::Poll"),
        Slot::Missing("IDirectInputDeviceA::SendDeviceData"),
        Slot::Missing("IDirectInputDeviceA::EnumEffectsInFile"),
        Slot::Missing("IDirectInputDeviceA::WriteEffectToFile"),
    ],
};

/// IDirectInputDevice7W (と古い版の IDirectInputDeviceW・IDirectInputDevice2W)。
pub static IDIRECTINPUTDEVICEW: Interface = Interface {
    module: crate::win::api::Dll::Dinput,
    name: "IDirectInputDeviceW",
    slots: &[
        Slot::Api(api!(Dinput, "IDirectInputDevice::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::AddRef", typed add_ref)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Release", typed release)),
        Slot::Missing("IDirectInputDeviceW::GetCapabilities"),
        Slot::Missing("IDirectInputDeviceW::EnumObjects"),
        Slot::Missing("IDirectInputDeviceW::GetProperty"),
        Slot::Missing("IDirectInputDeviceW::SetProperty"),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Acquire", typed acquire)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Unacquire", typed unacquire)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetDeviceState", typed get_device_state)),
        Slot::Missing("IDirectInputDeviceW::GetDeviceData"),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SetDataFormat", typed set_data_format)),
        Slot::Missing("IDirectInputDeviceW::SetEventNotification"),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SetCooperativeLevel", typed set_cooperative_level)),
        Slot::Missing("IDirectInputDeviceW::GetObjectInfo"),
        Slot::Missing("IDirectInputDeviceW::GetDeviceInfo"),
        Slot::Missing("IDirectInputDeviceW::RunControlPanel"),
        Slot::Missing("IDirectInputDeviceW::Initialize"),
        Slot::Missing("IDirectInputDeviceW::CreateEffect"),
        Slot::Missing("IDirectInputDeviceW::EnumEffects"),
        Slot::Missing("IDirectInputDeviceW::GetEffectInfo"),
        Slot::Missing("IDirectInputDeviceW::GetForceFeedbackState"),
        Slot::Missing("IDirectInputDeviceW::SendForceFeedbackCommand"),
        Slot::Missing("IDirectInputDeviceW::EnumCreatedEffectObjects"),
        Slot::Missing("IDirectInputDeviceW::Escape"),
        Slot::Missing("IDirectInputDeviceW::Poll"),
        Slot::Missing("IDirectInputDeviceW::SendDeviceData"),
        Slot::Missing("IDirectInputDeviceW::EnumEffectsInFile"),
        Slot::Missing("IDirectInputDeviceW::WriteEffectToFile"),
    ],
};

/// IDirectInputDevice の IUnknown。
pub static IDIRECTINPUTDEVICE_UNKNOWN: Interface = Interface {
    module: crate::win::api::Dll::Dinput,
    name: "IDirectInputDeviceUnknown",
    slots: &[
        Slot::Api(api!(Dinput, "IDirectInputDevice::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::AddRef", typed add_ref)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Release", typed release)),
    ],
};
