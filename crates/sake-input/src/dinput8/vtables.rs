//! インターフェイスの仮想関数の表。並びは DirectX 9 SDK の dinput.h (DIRECTINPUT_VERSION 0x0800) の宣言の順。
//!
//! A と W の表は別のポインタに結び付く (Windows 実機 guest/dinput8.golden の *.query.w)。文字を受け渡さない方法は A と W で同じ
//! 処理を指す。実装していない方法は、呼ばれたら実装していない import として止まる。

use super::desk::{UserDesk, UserDesks, view};
use sake_dinput_core::handlers::{data, enumerate, factory, force, unknown, format, holding, notice, property, reading};
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// IDirectInput8A。
pub static IDIRECTINPUT8A: Interface = Interface {
    module: sake::win::api::Dll::Dinput8,
    name: "IDirectInput8A",
    slots: &[
        Slot::Api(api!(Dinput8, "IDirectInput8::QueryInterface", step(view) unknown::QueryInterface<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::AddRef", pure(view) unknown::add_ref::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::Release", step(view) unknown::Release<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::CreateDevice", step(view) factory::Create<UserDesks, factory::CreateDevice>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::EnumDevices", step(view) enumerate::Enumerate<UserDesks, enumerate::Devices>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::GetDeviceStatus", pure(view) force::get_device_status::<UserDesk>)),
        Slot::Missing("IDirectInput8A::RunControlPanel"),
        Slot::Api(api!(Dinput8, "IDirectInput8::Initialize", pure(view) force::initialize::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::FindDevice", pure(view) force::find_device::<UserDesk>)),
        Slot::Missing("IDirectInput8A::EnumDevicesBySemantics"),
        Slot::Missing("IDirectInput8A::ConfigureDevices"),
    ],
};

/// IDirectInput8W。
pub static IDIRECTINPUT8W: Interface = Interface {
    module: sake::win::api::Dll::Dinput8,
    name: "IDirectInput8W",
    slots: &[
        Slot::Api(api!(Dinput8, "IDirectInput8::QueryInterface", step(view) unknown::QueryInterface<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::AddRef", pure(view) unknown::add_ref::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::Release", step(view) unknown::Release<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::CreateDevice", step(view) factory::Create<UserDesks, factory::CreateDevice>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::EnumDevices", step(view) enumerate::Enumerate<UserDesks, enumerate::Devices>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::GetDeviceStatus", pure(view) force::get_device_status::<UserDesk>)),
        Slot::Missing("IDirectInput8W::RunControlPanel"),
        Slot::Api(api!(Dinput8, "IDirectInput8::Initialize", pure(view) force::initialize::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::FindDevice", pure(view) force::find_device::<UserDesk>)),
        Slot::Missing("IDirectInput8W::EnumDevicesBySemantics"),
        Slot::Missing("IDirectInput8W::ConfigureDevices"),
    ],
};

/// IDirectInput8 の IUnknown。
pub static IDIRECTINPUT8_UNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::Dinput8,
    name: "IDirectInput8Unknown",
    slots: &[
        Slot::Api(api!(Dinput8, "IDirectInput8::QueryInterface", step(view) unknown::QueryInterface<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::AddRef", pure(view) unknown::add_ref::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInput8::Release", step(view) unknown::Release<UserDesks>)),
    ],
};

/// IDirectInputDevice8A。
pub static IDIRECTINPUTDEVICE8A: Interface = Interface {
    module: sake::win::api::Dll::Dinput8,
    name: "IDirectInputDevice8A",
    slots: &[
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::QueryInterface", step(view) unknown::QueryInterface<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::AddRef", pure(view) unknown::add_ref::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Release", step(view) unknown::Release<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetCapabilities", pure(view) reading::get_capabilities::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::EnumObjects", step(view) enumerate::Enumerate<UserDesks, enumerate::Objects>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetProperty", pure(view) property::get_property::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetProperty", pure(view) property::set_property::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Acquire", pure(view) holding::acquire::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Unacquire", pure(view) holding::unacquire::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetDeviceState", pure(view) reading::get_device_state::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetDeviceData", pure(view) data::get_device_data::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetDataFormat", pure(view) format::set_data_format::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetEventNotification", step(view) notice::SetEventNotification<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetCooperativeLevel", pure(view) holding::set_cooperative_level::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetObjectInfo", pure(view) enumerate::get_object_info::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetDeviceInfo", pure(view) enumerate::get_device_info::<UserDesk>)),
        Slot::Missing("IDirectInputDevice8A::RunControlPanel"),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Initialize", pure(view) force::initialize_device::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::CreateEffect", pure(view) force::create_effect::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::EnumEffects", pure(view) force::enum_effects::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetEffectInfo", pure(view) force::get_effect_info::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetForceFeedbackState", pure(view) force::get_force_state::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SendForceFeedbackCommand", pure(view) force::send_force_command::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::EnumCreatedEffectObjects", pure(view) force::enum_created_effects::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Escape", pure(view) force::escape::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Poll", pure(view) reading::poll::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SendDeviceData", pure(view) force::send_device_data::<UserDesk>)),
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
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::QueryInterface", step(view) unknown::QueryInterface<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::AddRef", pure(view) unknown::add_ref::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Release", step(view) unknown::Release<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetCapabilities", pure(view) reading::get_capabilities::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::EnumObjects", step(view) enumerate::Enumerate<UserDesks, enumerate::Objects>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetProperty", pure(view) property::get_property::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetProperty", pure(view) property::set_property::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Acquire", pure(view) holding::acquire::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Unacquire", pure(view) holding::unacquire::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetDeviceState", pure(view) reading::get_device_state::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetDeviceData", pure(view) data::get_device_data::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetDataFormat", pure(view) format::set_data_format::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetEventNotification", step(view) notice::SetEventNotification<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SetCooperativeLevel", pure(view) holding::set_cooperative_level::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetObjectInfo", pure(view) enumerate::get_object_info::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetDeviceInfo", pure(view) enumerate::get_device_info::<UserDesk>)),
        Slot::Missing("IDirectInputDevice8W::RunControlPanel"),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Initialize", pure(view) force::initialize_device::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::CreateEffect", pure(view) force::create_effect::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::EnumEffects", pure(view) force::enum_effects::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetEffectInfo", pure(view) force::get_effect_info::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::GetForceFeedbackState", pure(view) force::get_force_state::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SendForceFeedbackCommand", pure(view) force::send_force_command::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::EnumCreatedEffectObjects", pure(view) force::enum_created_effects::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Escape", pure(view) force::escape::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Poll", pure(view) reading::poll::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::SendDeviceData", pure(view) force::send_device_data::<UserDesk>)),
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
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::QueryInterface", step(view) unknown::QueryInterface<UserDesks>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::AddRef", pure(view) unknown::add_ref::<UserDesk>)),
        Slot::Api(api!(Dinput8, "IDirectInputDevice8::Release", step(view) unknown::Release<UserDesks>)),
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
