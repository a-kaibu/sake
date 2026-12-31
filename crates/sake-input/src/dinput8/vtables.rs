//! インターフェイスの仮想関数の表。並びは DirectX 9 SDK の dinput.h (DIRECTINPUT_VERSION 0x0800) の宣言の順。
//!
//! A と W の表は別のポインタに結び付く (Windows 実機 guest/dinput8.golden の *.query.w)。文字を受け渡さない方法は A と W で同じ
//! 処理を指す。実装していない方法は、呼ばれたら実装していない import として止まる。

use crate::dinput8::force::{create_effect, enum_created_effects, enum_effects, escape, find_device, get_device_status, get_effect_info, get_force_state, initialize, initialize_device, send_device_data, send_force_command};
use super::desk::{UserDesk, UserDesks, view};
use sake_dinput_core::handlers::{data, enumerate, factory, unknown, format, holding, notice, property, reading};
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// IDirectInput8A。
pub static IDIRECTINPUT8A: Interface = Interface {
    module: sake::win::api::Dll::Dinput8,
    name: "IDirectInput8A",
    slots: &[
        Slot::Api(api!(Dinput8, "IDirectInput8::QueryInterface", narrow step(view) unknown::QueryInterface<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::AddRef", narrow pure(view) unknown::add_ref::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::Release", narrow step(view) unknown::Release<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::CreateDevice", narrow step(view) factory::Create<UserDesks, factory::CreateDevice>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::EnumDevices", narrow step(view) enumerate::Enumerate<UserDesks, enumerate::Devices>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::GetDeviceStatus", get_device_status)),
        Slot::Missing("IDirectInput8A::RunControlPanel"),
        Slot::Api(api!(Dinput8, "IDirectInput8::Initialize", initialize)),
        Slot::Api(api!(Dinput8, "IDirectInput8::FindDevice", find_device)),
        Slot::Missing("IDirectInput8A::EnumDevicesBySemantics"),
        Slot::Missing("IDirectInput8A::ConfigureDevices"),
    ],
};

/// IDirectInput8W。
pub static IDIRECTINPUT8W: Interface = Interface {
    module: sake::win::api::Dll::Dinput8,
    name: "IDirectInput8W",
    slots: &[
        Slot::Api(api!(Dinput8, "IDirectInput8::QueryInterface", narrow step(view) unknown::QueryInterface<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::AddRef", narrow pure(view) unknown::add_ref::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::Release", narrow step(view) unknown::Release<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::CreateDevice", narrow step(view) factory::Create<UserDesks, factory::CreateDevice>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::EnumDevices", narrow step(view) enumerate::Enumerate<UserDesks, enumerate::Devices>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::GetDeviceStatus", get_device_status)),
        Slot::Missing("IDirectInput8W::RunControlPanel"),
        Slot::Api(api!(Dinput8, "IDirectInput8::Initialize", initialize)),
        Slot::Api(api!(Dinput8, "IDirectInput8::FindDevice", find_device)),
        Slot::Missing("IDirectInput8W::EnumDevicesBySemantics"),
        Slot::Missing("IDirectInput8W::ConfigureDevices"),
    ],
};

/// IDirectInput8 の IUnknown。
pub static IDIRECTINPUT8_UNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::Dinput8,
    name: "IDirectInput8Unknown",
    slots: &[
        Slot::Api(api!(Dinput8, "IDirectInput8::QueryInterface", narrow step(view) unknown::QueryInterface<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::AddRef", narrow pure(view) unknown::add_ref::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::Release", narrow step(view) unknown::Release<UserDesks>)),
    ],
};

/// IDirectInputDevice8A。
pub static IDIRECTINPUTDEVICE8A: Interface = Interface {
    module: sake::win::api::Dll::Dinput8,
    name: "IDirectInputDevice8A",
    slots: &[
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::QueryInterface", narrow step(view) unknown::QueryInterface<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::AddRef", narrow pure(view) unknown::add_ref::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Release", narrow step(view) unknown::Release<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetCapabilities", narrow pure(view) reading::get_capabilities::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::EnumObjects", narrow step(view) enumerate::Enumerate<UserDesks, enumerate::Objects>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetProperty", narrow pure(view) property::get_property::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetProperty", narrow pure(view) property::set_property::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Acquire", narrow pure(view) holding::acquire::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Unacquire", narrow pure(view) holding::unacquire::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetDeviceState", narrow pure(view) reading::get_device_state::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetDeviceData", narrow pure(view) data::get_device_data::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetDataFormat", narrow pure(view) format::set_data_format::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetEventNotification", narrow step(view) notice::SetEventNotification<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetCooperativeLevel", narrow pure(view) holding::set_cooperative_level::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetObjectInfo", narrow pure(view) enumerate::get_object_info::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetDeviceInfo", narrow pure(view) enumerate::get_device_info::<UserDesk>)),
        Slot::Missing("IDirectInputDevice8A::RunControlPanel"),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Initialize", initialize_device)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::CreateEffect", create_effect)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::EnumEffects", enum_effects)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetEffectInfo", get_effect_info)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetForceFeedbackState", get_force_state)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SendForceFeedbackCommand", send_force_command)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::EnumCreatedEffectObjects", enum_created_effects)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Escape", escape)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Poll", narrow pure(view) reading::poll::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SendDeviceData", send_device_data)),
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
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::QueryInterface", narrow step(view) unknown::QueryInterface<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::AddRef", narrow pure(view) unknown::add_ref::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Release", narrow step(view) unknown::Release<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetCapabilities", narrow pure(view) reading::get_capabilities::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::EnumObjects", narrow step(view) enumerate::Enumerate<UserDesks, enumerate::Objects>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetProperty", narrow pure(view) property::get_property::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetProperty", narrow pure(view) property::set_property::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Acquire", narrow pure(view) holding::acquire::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Unacquire", narrow pure(view) holding::unacquire::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetDeviceState", narrow pure(view) reading::get_device_state::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetDeviceData", narrow pure(view) data::get_device_data::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetDataFormat", narrow pure(view) format::set_data_format::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetEventNotification", narrow step(view) notice::SetEventNotification<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetCooperativeLevel", narrow pure(view) holding::set_cooperative_level::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetObjectInfo", narrow pure(view) enumerate::get_object_info::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetDeviceInfo", narrow pure(view) enumerate::get_device_info::<UserDesk>)),
        Slot::Missing("IDirectInputDevice8W::RunControlPanel"),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Initialize", initialize_device)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::CreateEffect", create_effect)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::EnumEffects", enum_effects)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetEffectInfo", get_effect_info)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetForceFeedbackState", get_force_state)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SendForceFeedbackCommand", send_force_command)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::EnumCreatedEffectObjects", enum_created_effects)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Escape", escape)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Poll", narrow pure(view) reading::poll::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SendDeviceData", send_device_data)),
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
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::QueryInterface", narrow step(view) unknown::QueryInterface<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::AddRef", narrow pure(view) unknown::add_ref::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Release", narrow step(view) unknown::Release<UserDesks>)),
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
