//! 状態を尋ねる小さな関数の表 ([`sake_user32_core::ask`])。

use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake_user32_core::ask;
use sake::win::step::Guest;

use crate::User;

/// 関数の表。
pub static APIS: [Api; 7] = [
    row!(User32, "NotifyWinEvent", pure(nothing) ask::notify_win_event),
    row!(User32, "GetPointerType", pure(memory) ask::get_pointer_type),
    row!(User32, "IsImmersiveProcess", pure(nothing) ask::is_immersive_process),
    row!(User32, "IsMouseInPointerEnabled", pure(nothing) ask::is_mouse_in_pointer_enabled),
    row!(User32, "MessageBeep", pure(nothing) ask::message_beep),
    row!(User32, "WaitForInputIdle", pure(nothing) ask::wait_for_input_idle),
    row!(User32, "TranslateMDISysAccel", pure(nothing) ask::translate_mdi_sys_accel),
];

const fn nothing(_: &Ctx<'_, '_, User>) {}

pub(crate) fn memory<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Guest<'a> {
    let process = ctx.process();
    let (_, _, _, env) = ctx.layers();
    Guest::new(env, process)
}
