//! dinput.dll のインターフェイスの仮想関数の表。並びは DirectX 7 SDK の dinput.h の IDirectInput7・IDirectInputDevice7 の宣言の順。
//!
//! 古い版の表は新しい版の表の頭と同じなので、三つの版の照会が一つのポインタを返す (Windows 実機 guest/dinput5.golden)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

use crate::dinput8::force::{create_effect, enum_created_effects, enum_effects, escape, find_device, get_device_status, get_effect_info, get_force_state, initialize, initialize_device, send_device_data, send_force_command};
use crate::dinput8::desk::{UserDesk, UserDesks, view};
use sake_dinput_core::handlers::{data, enumerate, factory, unknown, format, holding, notice, property, reading};
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// IDirectInput7A (と古い版の IDirectInputA・IDirectInput2A)。
pub static IDIRECTINPUTA: Interface = Interface {
    module: sake::win::api::Dll::Dinput,
    name: "IDirectInputA",
    slots: &[
        Slot::Api(api!(Dinput, "IDirectInput::QueryInterface", narrow step(view) unknown::QueryInterface<UserDesks>)),
        Slot::Api(api!(Dinput, "IDirectInput::AddRef", narrow pure(view) unknown::add_ref::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInput::Release", narrow step(view) unknown::Release<UserDesks>)),
        Slot::Api(api!(Dinput, "IDirectInput::CreateDevice", narrow step(view) factory::Create<UserDesks, factory::CreateDevice>)),
        Slot::Api(api!(Dinput, "IDirectInput::EnumDevices", narrow step(view) enumerate::Enumerate<UserDesks, enumerate::Devices>)),
        Slot::Api(api!(Dinput, "IDirectInput::GetDeviceStatus", get_device_status)),
        Slot::Missing("IDirectInputA::RunControlPanel"),
        Slot::Api(api!(Dinput, "IDirectInput::Initialize", initialize)),
        Slot::Api(api!(Dinput, "IDirectInput::FindDevice", find_device)),
        Slot::Api(api!(Dinput, "IDirectInput7::CreateDeviceEx", narrow step(view) factory::Create<UserDesks, factory::CreateDeviceEx>)),
    ],
};

/// IDirectInput7W (と古い版の IDirectInputW・IDirectInput2W)。
pub static IDIRECTINPUTW: Interface = Interface {
    module: sake::win::api::Dll::Dinput,
    name: "IDirectInputW",
    slots: &[
        Slot::Api(api!(Dinput, "IDirectInput::QueryInterface", narrow step(view) unknown::QueryInterface<UserDesks>)),
        Slot::Api(api!(Dinput, "IDirectInput::AddRef", narrow pure(view) unknown::add_ref::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInput::Release", narrow step(view) unknown::Release<UserDesks>)),
        Slot::Api(api!(Dinput, "IDirectInput::CreateDevice", narrow step(view) factory::Create<UserDesks, factory::CreateDevice>)),
        Slot::Api(api!(Dinput, "IDirectInput::EnumDevices", narrow step(view) enumerate::Enumerate<UserDesks, enumerate::Devices>)),
        Slot::Api(api!(Dinput, "IDirectInput::GetDeviceStatus", get_device_status)),
        Slot::Missing("IDirectInputW::RunControlPanel"),
        Slot::Api(api!(Dinput, "IDirectInput::Initialize", initialize)),
        Slot::Api(api!(Dinput, "IDirectInput::FindDevice", find_device)),
        Slot::Api(api!(Dinput, "IDirectInput7::CreateDeviceEx", narrow step(view) factory::Create<UserDesks, factory::CreateDeviceEx>)),
    ],
};

/// IDirectInput の IUnknown。
pub static IDIRECTINPUT_UNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::Dinput,
    name: "IDirectInputUnknown",
    slots: &[
        Slot::Api(api!(Dinput, "IDirectInput::QueryInterface", narrow step(view) unknown::QueryInterface<UserDesks>)),
        Slot::Api(api!(Dinput, "IDirectInput::AddRef", narrow pure(view) unknown::add_ref::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInput::Release", narrow step(view) unknown::Release<UserDesks>)),
    ],
};

/// IDirectInputDevice7A (と古い版の IDirectInputDeviceA・IDirectInputDevice2A)。
pub static IDIRECTINPUTDEVICEA: Interface = Interface {
    module: sake::win::api::Dll::Dinput,
    name: "IDirectInputDeviceA",
    slots: &[
        Slot::Api(api!(Dinput, "IDirectInputDevice::QueryInterface", narrow step(view) unknown::QueryInterface<UserDesks>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::AddRef", narrow pure(view) unknown::add_ref::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Release", narrow step(view) unknown::Release<UserDesks>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetCapabilities", narrow pure(view) reading::get_capabilities::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::EnumObjects", narrow step(view) enumerate::Enumerate<UserDesks, enumerate::Objects>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetProperty", narrow pure(view) property::get_property::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SetProperty", narrow pure(view) property::set_property::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Acquire", narrow pure(view) holding::acquire::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Unacquire", narrow pure(view) holding::unacquire::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetDeviceState", narrow pure(view) reading::get_device_state::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetDeviceData", narrow pure(view) data::get_device_data::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SetDataFormat", narrow pure(view) format::set_data_format::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SetEventNotification", narrow step(view) notice::SetEventNotification<UserDesks>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SetCooperativeLevel", narrow pure(view) holding::set_cooperative_level::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetObjectInfo", narrow pure(view) enumerate::get_object_info::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetDeviceInfo", narrow pure(view) enumerate::get_device_info::<UserDesk>)),
        Slot::Missing("IDirectInputDeviceA::RunControlPanel"),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Initialize", initialize_device)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::CreateEffect", create_effect)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::EnumEffects", enum_effects)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetEffectInfo", get_effect_info)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetForceFeedbackState", get_force_state)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SendForceFeedbackCommand", send_force_command)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::EnumCreatedEffectObjects", enum_created_effects)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Escape", escape)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Poll", narrow pure(view) reading::poll::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SendDeviceData", send_device_data)),
        Slot::Missing("IDirectInputDeviceA::EnumEffectsInFile"),
        Slot::Missing("IDirectInputDeviceA::WriteEffectToFile"),
    ],
};

/// IDirectInputDevice7W (と古い版の IDirectInputDeviceW・IDirectInputDevice2W)。
pub static IDIRECTINPUTDEVICEW: Interface = Interface {
    module: sake::win::api::Dll::Dinput,
    name: "IDirectInputDeviceW",
    slots: &[
        Slot::Api(api!(Dinput, "IDirectInputDevice::QueryInterface", narrow step(view) unknown::QueryInterface<UserDesks>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::AddRef", narrow pure(view) unknown::add_ref::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Release", narrow step(view) unknown::Release<UserDesks>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetCapabilities", narrow pure(view) reading::get_capabilities::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::EnumObjects", narrow step(view) enumerate::Enumerate<UserDesks, enumerate::Objects>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetProperty", narrow pure(view) property::get_property::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SetProperty", narrow pure(view) property::set_property::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Acquire", narrow pure(view) holding::acquire::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Unacquire", narrow pure(view) holding::unacquire::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetDeviceState", narrow pure(view) reading::get_device_state::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetDeviceData", narrow pure(view) data::get_device_data::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SetDataFormat", narrow pure(view) format::set_data_format::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SetEventNotification", narrow step(view) notice::SetEventNotification<UserDesks>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SetCooperativeLevel", narrow pure(view) holding::set_cooperative_level::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetObjectInfo", narrow pure(view) enumerate::get_object_info::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetDeviceInfo", narrow pure(view) enumerate::get_device_info::<UserDesk>)),
        Slot::Missing("IDirectInputDeviceW::RunControlPanel"),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Initialize", initialize_device)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::CreateEffect", create_effect)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::EnumEffects", enum_effects)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetEffectInfo", get_effect_info)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::GetForceFeedbackState", get_force_state)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SendForceFeedbackCommand", send_force_command)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::EnumCreatedEffectObjects", enum_created_effects)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Escape", escape)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Poll", narrow pure(view) reading::poll::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::SendDeviceData", send_device_data)),
        Slot::Missing("IDirectInputDeviceW::EnumEffectsInFile"),
        Slot::Missing("IDirectInputDeviceW::WriteEffectToFile"),
    ],
};

/// IDirectInputDevice の IUnknown。
pub static IDIRECTINPUTDEVICE_UNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::Dinput,
    name: "IDirectInputDeviceUnknown",
    slots: &[
        Slot::Api(api!(Dinput, "IDirectInputDevice::QueryInterface", narrow step(view) unknown::QueryInterface<UserDesks>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::AddRef", narrow pure(view) unknown::add_ref::<UserDesk>)),
        Slot::Api(api!(Dinput, "IDirectInputDevice::Release", narrow step(view) unknown::Release<UserDesks>)),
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
