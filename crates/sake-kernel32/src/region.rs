//! 国と表示言語、パッケージの名前、DEP の方針の関数の表。処理は [`sake_kernel32_core`] の geo・locale::preferred・
//! package・dep。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::step::Guest;
use sake_kernel32_core::dep::{Protected, get_process_dep_policy, set_process_dep_policy};
use sake_kernel32_core::geo::{Located, get_geo_info_a, get_geo_info_w, get_user_geo_id};
use sake_kernel32_core::locale::preferred::{Speaking, get_system_preferred, get_thread_preferred, set_thread_preferred};
use sake_kernel32_core::package::current_package;

/// 関数の表。
pub static APIS: [Api; 12] = [
    api!(Kernel32, "GetUserGeoID", narrow pure(located) get_user_geo_id),
    api!(Kernel32, "GetGeoInfoA", narrow pure(located) get_geo_info_a),
    api!(Kernel32, "GetGeoInfoW", narrow pure(located) get_geo_info_w),
    api!(Kernel32, "GetUserPreferredUILanguages", narrow pure(speaking) get_system_preferred),
    api!(Kernel32, "GetSystemPreferredUILanguages", narrow pure(speaking) get_system_preferred),
    api!(Kernel32, "GetThreadPreferredUILanguages", narrow pure(speaking) get_thread_preferred),
    api!(Kernel32, "SetThreadPreferredUILanguages", narrow pure(speaking) set_thread_preferred),
    api!(Kernel32, "GetCurrentPackageId", narrow pure(nothing) current_package),
    api!(Kernel32, "GetCurrentPackageFullName", narrow pure(nothing) current_package),
    api!(Kernel32, "GetCurrentPackageFamilyName", narrow pure(nothing) current_package),
    api!(Kernel32, "GetProcessDEPPolicy", narrow pure(protected) get_process_dep_policy),
    api!(Kernel32, "SetProcessDEPPolicy", narrow pure(protected) set_process_dep_policy),
];

fn located<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Located<'a> {
    let process = ctx.process();
    let (dll, core, env) = ctx.parts();
    Located { code_page: core.code_page, named: &mut dll.geo_named, guest: Guest::new(env, process) }
}

/// 呼び出しの文脈を、表示言語の関数の借りる状態にする。
pub fn speaking<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Speaking<'a> {
    let process = ctx.process();
    let thread = ctx.thread();
    let (dll, core, env) = ctx.parts();
    Speaking { code_page: core.code_page, thread, preferred: &mut dll.preferred, guest: Guest::new(env, process) }
}

fn protected<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Protected<'a> {
    let process = ctx.process();
    let (_, core, env) = ctx.parts();
    Protected { image: core.image_base, guest: Guest::new(env, process) }
}

const fn nothing(_: &mut Ctx<'_, '_, Kernel32>) {}
