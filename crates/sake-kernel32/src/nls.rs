//! 地域 (ロケール) の関数の表。処理は [`sake_kernel32_core::locale::calls`] と [`sake_kernel32_core::locale::enumerate`]。

use sake::win::api::{Api, Widths, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::step::Guest;
use sake_kernel32_core::locale::resolve::resolve_locale_name;
use sake_kernel32_core::callbacks::Lists;
use sake_kernel32_core::locale::calls::{Localed, info, named, numbers, threads};
use sake_kernel32_core::locale::enumerate::{EnumSystemLocalesA, EnumSystemLocalesEx, EnumSystemLocalesW};

/// 地域の関数。
pub static APIS: [Api; 21] = [
    api!(Kernel32, "EnumSystemLocalesA", narrow step(nothing) Lists<EnumSystemLocalesA>),
    api!(Kernel32, "EnumSystemLocalesEx", narrow step(nothing) Lists<EnumSystemLocalesEx>),
    api!(Kernel32, "EnumSystemLocalesW", narrow step(nothing) Lists<EnumSystemLocalesW>),
    api!(Kernel32, "IsValidLocaleName", pure(localed) named::is_valid_locale_name),
    api!(Kernel32, "GetLocaleInfoA", pure(localed) info::get_locale_info_a),
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetThreadLocale", pure(localed) threads::get_thread_locale) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "SetThreadLocale", pure(localed) threads::set_thread_locale) },
    api!(Kernel32, "GetUserDefaultLCID", pure(localed) threads::default_lcid),
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetSystemDefaultLCID", pure(localed) threads::default_lcid) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetSystemDefaultLangID", pure(localed) threads::get_system_default_lang_id) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetUserDefaultLangID", pure(localed) threads::get_system_default_lang_id) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetUserDefaultUILanguage", pure(localed) threads::get_system_default_lang_id) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetSystemDefaultUILanguage", pure(localed) threads::get_system_default_lang_id) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "ConvertDefaultLocale", pure(localed) numbers::convert_default_locale) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetSystemDefaultLocaleName", pure(localed) numbers::get_system_default_locale_name) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "LCIDToLocaleName", pure(localed) numbers::lcid_to_locale_name) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "LocaleNameToLCID", pure(localed) numbers::locale_name_to_lcid) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetUserDefaultLocaleName", pure(localed) named::get_user_default_locale_name) },
    api!(Kernel32, "ResolveLocaleName", narrow pure(localed) resolve_locale_name),
    api!(Kernel32, "GetLocaleInfoEx", pure(localed) named::get_locale_info_ex),
    api!(Kernel32, "GetLocaleInfoW", pure(localed) named::get_locale_info_w),
];

/// 地域の関数の借りる状態。
fn localed<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Localed<'a> {
    let process = ctx.process();
    let thread = ctx.thread();
    let (dll, core, env) = ctx.parts();
    Localed { code_page: core.code_page, own: core.thread_locale_mut(thread), accepted: &mut dll.accepted_names, guest: Guest::new(env, process) }
}

/// 地域の列挙の借りる状態 (無い)。
const fn nothing(_: &mut Ctx<'_, '_, Kernel32>) {}
