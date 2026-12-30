//! 生の入力の関数 (user32 の `GetRawInputDeviceList`・`RegisterRawInputDevices`・`GetRegisteredRawInputDevices`・
//! `GetRawInputData`・`GetRawInputDeviceInfoA`・W・`GetRawInputBuffer`)。登録の規則と中身の並びは [`super::input::raw`]。
//!
//! Windows 実機 (808、guest/rawinput.golden の list.*・raw.*・registered・data.*、guest/rawmsg.golden の input・header) で測った。
//! - 成功は最後のエラーを変えない。失敗した登録は何も変えない。
//! - WM_INPUT のハンドルは、取り除いてから次のメッセージを取り除くまで使える。使えないハンドルは ERROR_INVALID_HANDLE で、入れ物の
//!   ある問い合わせでは大きさに 8 (64 ビットの見出しとの差) を足す。足りない大きさは ERROR_INSUFFICIENT_BUFFER で、要る大きさに
//!   8 を足した値を書く。

use sake::win::ctx::Ctx;
use sake::win::api::Api;
use sake::win::step::Guest as Caller;
use sake_ordered::BTreeMap;
use sake_user32_core::{rawcalls, rawinfo};
use crate::{Hwnd, User};

/// 生の入力の関数。
pub static APIS: [Api; 7] = [
    row!(User32, "GetRawInputDeviceList", pure(memory) rawinfo::get_raw_input_device_list),
    row!(User32, "RegisterRawInputDevices", narrow pure(registry) rawcalls::register_raw_input_devices, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetRegisteredRawInputDevices", narrow pure(registered) rawcalls::get_registered_raw_input_devices, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetRawInputData", narrow pure(data) rawcalls::get_raw_input_data, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetRawInputBuffer", pure(memory) rawinfo::get_raw_input_buffer),
    row!(User32, "GetRawInputDeviceInfoA", pure(memory) rawinfo::get_raw_input_device_info_a),
    row!(User32, "GetRawInputDeviceInfoW", pure(memory) rawinfo::get_raw_input_device_info_w),
];

fn memory<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> rawinfo::View<'a> {
    let (wide_program, process) = (ctx.view().is_wide(), ctx.process());
    let thread = ctx.thread();
    let (user, _, _, env) = ctx.layers();
    let queue = user.queues.get_mut(&thread).map(|queue| -> &mut dyn rawinfo::Pending { queue });
    rawinfo::View { wide_program, guest: Caller::new(env, process), queue }
}

/// # 契約
/// - 後: ウィンドウごとの、持ち主が呼んだプロセスかを添えた状態 @test(sake::guests rawinput::the_default_host_matches_windows)
fn registry<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> rawcalls::Registry<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    let owners: BTreeMap<Hwnd, bool> = user.windows.iter().filter_map(|(hwnd, window)| env.kernel.process_of(window.thread).ok().map(|owner| (*hwnd, owner == process))).collect();
    rawcalls::Registry { registrations: &mut user.raw_inputs, owners, process, guest: Caller::new(env, process) }
}

fn registered<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> rawcalls::Registered<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    rawcalls::Registered { registrations: user.raw_inputs.get(&process), guest: Caller::new(env, process) }
}

fn data<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> rawcalls::Data<'a> {
    let (process, thread) = (ctx.process(), ctx.thread());
    let (user, _, _, env) = ctx.layers();
    rawcalls::Data { raws: &user.raws, thread, guest: Caller::new(env, process) }
}
