//! キーボードの配列の関数の表の行。規則と処理は [`sake_user32_core::keyboard`]。LoadKeyboardLayoutA は配列を読み込む関数として
//! 表に載る。SetKeyboardState は待ち行列を作る頼みを出す ([`sake_user32_core::queued`])。

use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::step::{Guest};
use sake_user32_core::keyboard::calls::{self, Keyboard};
use sake_user32_core::keyboard::names;
use sake_user32_core::queued;

use crate::User;
use crate::frame::FirstUse;

/// キーボードの関数の借りる状態。
fn keyboard<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Keyboard<'a> {
    let (thread, wide_program) = (ctx.thread(), ctx.view().is_wide());
    let (user, core, env) = ctx.parts();
    let process = core.process;
    let own = core.thread_id(thread);
    Keyboard { guest: Guest::new(env, process), own, keys: user.queues.get(&thread).map(|queue| &queue.keys), wide_program }
}

/// LoadKeyboardLayoutA の借りる状態。
fn loading<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Guest<'a> {
    let process = ctx.core().process;
    Guest::new(ctx.env(), process)
}

/// キーボードの配列の関数。
pub static APIS: [Api; 23] = [
    row!(User32, "GetKeyboardLayout", pure(keyboard) calls::layout, FirstUse::BOTH),
    row!(User32, "GetKeyboardLayoutNameA", pure(keyboard) calls::layout_name),
    row!(User32, "GetKeyboardLayoutNameW", pure(keyboard) calls::layout_name_w),
    row!(User32, "GetKeyboardState", pure(keyboard) calls::keyboard_state),
    row!(User32, "MapVirtualKeyExA", pure(keyboard) calls::map_key_ex, FirstUse::CALLED),
    row!(User32, "MapVirtualKeyA", pure(keyboard) calls::map_key, FirstUse::CALLED),
    row!(User32, "MapVirtualKeyW", pure(keyboard) calls::map_key, FirstUse::CALLED),
    row!(User32, "MapVirtualKeyExW", pure(keyboard) calls::map_key_ex, FirstUse::CALLED),
    row!(User32, "ToAscii", pure(keyboard) calls::to_ascii, FirstUse::CALLED),
    row!(User32, "ToAsciiEx", pure(keyboard) calls::to_ascii_ex, FirstUse::CALLED),
    row!(User32, "ToUnicode", pure(keyboard) calls::to_unicode, FirstUse::CALLED),
    row!(User32, "ToUnicodeEx", pure(keyboard) calls::to_unicode_ex, FirstUse::CALLED),
    row!(User32, "GetKeyboardType", pure(keyboard) calls::keyboard_type, FirstUse::BOTH),
    row!(User32, "VkKeyScanA", pure(keyboard) names::vk_key_scan_a, FirstUse::CALLED),
    row!(User32, "VkKeyScanW", pure(keyboard) names::vk_key_scan_w, FirstUse::CALLED),
    row!(User32, "VkKeyScanExA", pure(keyboard) names::vk_key_scan_ex_a, FirstUse::CALLED),
    row!(User32, "VkKeyScanExW", pure(keyboard) names::vk_key_scan_ex_w, FirstUse::CALLED),
    row!(User32, "GetKeyNameTextA", pure(keyboard) names::key_name_a, FirstUse::CALLED),
    row!(User32, "GetKeyNameTextW", pure(keyboard) names::key_name_w, FirstUse::CALLED),
    row!(User32, "GetKeyboardLayoutList", pure(keyboard) names::layout_list, FirstUse::CALLED),
    row!(User32, "ActivateKeyboardLayout", pure(keyboard) names::activate, FirstUse::CALLED),
    row!(User32, "LoadKeyboardLayoutA", narrow pure(loading) calls::load_layout, FirstUse::UNMEASURED, loads Unmeasured),
    row!(User32, "SetKeyboardState", narrow step(crate::msg::queued::queuing) queued::SetKeyboardState<crate::seq::Step>, FirstUse::UNMEASURED),
];
