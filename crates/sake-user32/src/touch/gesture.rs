//! タッチ・ジェスチャー・ペン・画面の回転の関数の表 ([`sake_user32_core::gesture`])。

use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::step::Guest as Caller;
use sake_user32_core::gesture::{self, View, config, pointer};
use sake_user32_core::stray::Strays;

use crate::User;
use crate::ask::memory;

/// 関数の表。
pub static APIS: [Api; 23] = [
    row!(User32, "CloseTouchInputHandle", pure(nothing) gesture::close_input_handle),
    row!(User32, "GetTouchInputInfo", pure(nothing) gesture::get_touch_input_info),
    row!(User32, "CloseGestureInfoHandle", pure(nothing) gesture::close_input_handle),
    row!(User32, "GetGestureInfo", pure(memory) gesture::get_gesture_info),
    row!(User32, "SetGestureConfig", pure(view) config::set_gesture_config),
    row!(User32, "GetPointerPenInfo", pure(nothing) pointer::no_pointer_2),
    row!(User32, "GetPointerTouchInfo", pure(nothing) pointer::no_pointer_2),
    row!(User32, "GetPointerFrameTouchInfo", pure(nothing) pointer::no_pointer_3),
    row!(User32, "GetPointerFrameTouchInfoHistory", pure(nothing) pointer::no_pointer_4),
    row!(User32, "GetPointerFrameInfo", pure(nothing) pointer::no_pointer_3),
    row!(User32, "GetPointerFrameInfoHistory", pure(nothing) pointer::no_pointer_4),
    row!(User32, "GetPointerFramePenInfoHistory", pure(nothing) pointer::no_pointer_4),
    row!(User32, "GetPointerPenInfoHistory", pure(nothing) pointer::no_pointer_3),
    row!(User32, "GetPointerTouchpadInfo", pure(nothing) pointer::no_touchpad_2),
    row!(User32, "GetPointerTouchpadInfoHistory", pure(nothing) pointer::no_touchpad_3),
    row!(User32, "GetPointerInputTransform", pure(nothing) pointer::get_pointer_input_transform),
    row!(User32, "SkipPointerFrameMessages", pure(nothing) pointer::skip_pointer_frame_messages),
    row!(User32, "GetRawPointerDeviceData", pure(nothing) pointer::get_raw_pointer_device_data),
    row!(User32, "GetPointerDeviceProperties", pure(nothing) pointer::get_pointer_device_properties),
    row!(User32, "GetPointerDeviceRects", pure(view) gesture::get_pointer_device_rects),
    row!(User32, "GetDisplayAutoRotationPreferences", pure(view) gesture::get_rotation_preferences),
    row!(User32, "SetDisplayAutoRotationPreferences", pure(view) gesture::set_rotation_preferences),
    row!(User32, "GetAutoRotationState", pure(memory) gesture::get_auto_rotation_state),
];

const fn nothing(_: &Ctx<'_, '_, User>) {}

fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    let screen = user.desktop.screen().size();
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    View { windows: &user.windows, strays, screen, rotation: &mut user.digitizer.rotation, guest: Caller::new(env, process) }
}
