//! キーボードの配列の関数の表の行。規則と処理は [`sake_user32_core::keyboard`]。LoadKeyboardLayoutA は配列を読み込む関数として
//! 表に載り、SetKeyboardState は待ち行列を作るので、引数の確かめと読み取りだけを呼ぶ。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, TRUE};
use sake::win::args::Flags;
use sake::win::ctx::Ctx;
use sake::win::step::{Guest, concluded};
use sake_user32_core::keyboard::calls::{self, Keyboard};
use sake_user32_core::keyboard::names;
use sake_user32_core::keys::Keys;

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

/// キーボードの配列の関数。
pub static APIS: [Api; 22] = [
    row!(User32, "GetKeyboardLayout", pure(keyboard) calls::layout, FirstUse::BOTH),
    row!(User32, "GetKeyboardLayoutNameA", pure(keyboard) calls::layout_name),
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
    row!(User32, "LoadKeyboardLayoutA", load_keyboard_layout_a, loads Unmeasured),
    row!(User32, "SetKeyboardState", set_keyboard_state),
];

/// # 契約
/// - 拒む: [`calls::load_layout`] の拒むもの
/// - 後: 米国の配列の HKL。最後のエラーを 0 にする @test(sake::guests keyboard::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Flags)) -> Result<Reply, End>)]
fn load_keyboard_layout_a(ctx: &mut Ctx<'_, '_, User>, args: (Va, Flags)) -> Result<Reply, End> {
    let process = ctx.core().process;
    let outcome = calls::load_layout(&mut Guest::new(ctx.env(), process), args);
    concluded(ctx, "LoadKeyboardLayoutA", outcome)
}

/// # 契約
/// - 拒む: 256 バイトを読めなければ `Unsupported`。待ち行列を作る kome の失敗なら `End`
/// - 後: 呼んだスレッドだけの同期のキーの状態を [`Keys::set_from`] の形にして TRUE (最後のエラーは変えない)。待ち行列の無いスレッドには待ち行列を作る @test(sake::guests kbstate::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn set_keyboard_state(ctx: &mut Ctx<'_, '_, User>, (state,): (Va,)) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let process = ctx.core().process;
    let read = calls::read_state(&mut Guest::new(ctx.env(), process), state);
    let bytes = match read {
        Ok(bytes) => bytes,
        Err(halt) => return concluded(ctx, "SetKeyboardState", Err(halt)),
    };
    crate::msg::ensure_queue_in(ctx, thread)?;
    crate::msg::queue(ctx.dll_mut(), thread)?.keys = Keys::set_from(bytes);
    Ok(Reply::Return(TRUE))
}
