//! 地域 (ロケール) の関数の表と、呼び戻しを呼ぶ列挙 (`EnumSystemLocalesA`・`EnumSystemLocalesEx`)。処理は
//! [`sake_kernel32_core::locale::calls`]。
//!
//! EnumSystemLocalesEx (guest/localesex.golden): LOCALE_WINDOWS | LOCALE_SUPPLEMENTAL で、実機の 913 の地域を表の順に
//! (名前, 旗, lParam) で呼び戻す。国の無い地域の旗は 0x11、国のある地域と不変の地域 (空の名前) は 0x21。呼び戻しが
//! FALSE なら止めて TRUE。LOCALE_ALTERNATE_SORTS は並べ方だけが違う地域を表の順に呼び戻す (guest/localealt.golden)。NULL の呼び戻しは 0 と ERROR_INVALID_PARAMETER。最後のエラーは変えない。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, Widths, api, unsupported};
use sake::win::args::{Flags, Param, Reserved};
use sake::win::callback::Arg;
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::Kernel32;
use sake::win::series::{self, OnZero};
use sake::win::step::Guest;
use sake_kernel32_core::locale::calls::info::{Listing, listing};
use sake_kernel32_core::locale::calls::named::kind_flags;
use sake_kernel32_core::locale::calls::{Localed, info, named, numbers, threads};
use sake_kernel32_core::locale::installed::{ALTERNATE_SORTS, INSTALLED};
use sake_kernel32_core::locale::names::{ALTERNATES, NAMED};

/// 地域の関数。
pub static APIS: [Api; 18] = [
    api!(Kernel32, "EnumSystemLocalesA", enum_system_locales_a),
    api!(Kernel32, "EnumSystemLocalesEx", enum_system_locales_ex),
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
    api!(Kernel32, "GetLocaleInfoEx", pure(localed) named::get_locale_info_ex),
    api!(Kernel32, "GetLocaleInfoW", pure(localed) named::get_locale_info_w),
];

/// 測った EnumSystemLocalesEx の旗 (LOCALE_WINDOWS | LOCALE_SUPPLEMENTAL)。
const WINDOWS_AND_SUPPLEMENTAL: u32 = 0x3;
/// 測った EnumSystemLocalesEx の旗 (LOCALE_ALTERNATE_SORTS)。
const ALTERNATE: u32 = 0x4;

/// 地域の関数の借りる状態。
fn localed<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Localed<'a> {
    let process = ctx.process();
    let thread = ctx.thread();
    let (dll, core, env) = ctx.parts();
    Localed { code_page: core.code_page, own: core.thread_locale_mut(thread), accepted: &mut dll.accepted_names, guest: Guest::new(env, process) }
}

/// `EnumSystemLocalesA`。
///
/// # 契約
/// - 拒む: 呼び戻しが NULL か測っていない旗は `Unsupported`
/// - 後: [`listing`] が断れば FALSE と ERROR_INVALID_FLAGS。さもなければ地域の番号を 8 桁の小文字の 16 進の文字列にして表の順に一つずつ呼び戻しへ渡し、0 が返るか尽きれば TRUE。最後のエラーは変えない @test(sake::guests locales::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Flags)) -> Result<Reply, End>)]
fn enum_system_locales_a(ctx: &mut Ctx<'_, '_, Kernel32>, (proc, flags): (Va, Flags)) -> Result<Reply, End> {
    const API: &str = "EnumSystemLocalesA";
    if proc.get() == 0 {
        return Err(unsupported(API, Kernel32Case::NullLocaleCallback));
    }
    let lcids: Vec<u32> = match listing(flags.0) {
        Listing::Installed => INSTALLED.iter().map(|entry| entry.lcid).collect(),
        Listing::AlternateSorts => ALTERNATE_SORTS.to_vec(),
        Listing::Refused => return ctx.fail(WinError::INVALID_FLAGS, FALSE),
        Listing::Unmeasured => return Err(unsupported(API, Kernel32Case::UnmeasuredLocaleFlags)),
    };
    let texts = lcids.iter().map(|lcid| format!("{lcid:08x}\0").into_bytes()).collect();
    Ok(series::each(proc, series::texts_only(texts), OnZero::Stop, TRUE))
}

/// UTF-16 にして終わりの 0 を足したバイト。
///
/// # 契約
/// - 後: 各文字の UTF-16 の単位を小さい端で並べ、2 バイトの 0 で終える @test(sake::guests localesex::the_default_host_matches_windows)
fn wide_bytes(text: &str) -> Vec<u8> {
    text.encode_utf16().chain(core::iter::once(0)).flat_map(u16::to_le_bytes).collect()
}

/// `EnumSystemLocalesEx(呼び戻し, 旗, lParam, 予約)`。
///
/// # 契約
/// - 拒む: LOCALE_WINDOWS | LOCALE_SUPPLEMENTAL か LOCALE_ALTERNATE_SORTS でない旗と NULL でない予約は `Unsupported`
/// - 後: 表の地域 (LOCALE_ALTERNATE_SORTS なら並べ方だけが違う地域) を順に (名前, 旗, lParam) で呼び戻し、FALSE が返るか尽きれば TRUE。NULL の呼び戻しは 0 と ERROR_INVALID_PARAMETER。最後のエラーは変えない (guest/localesex.golden の all・stop・null) @test(sake::guests localesex::the_default_host_matches_windows) @test(sake::guests localealt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Flags, Param, Reserved)) -> Result<Reply, End>)]
fn enum_system_locales_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (proc, flags, lparam, reserved): (Va, Flags, Param, Reserved)) -> Result<Reply, End> {
    const API: &str = "EnumSystemLocalesEx";
    if flags.0 != WINDOWS_AND_SUPPLEMENTAL && flags.0 != ALTERNATE {
        return Err(unsupported(API, Kernel32Case::UnmeasuredLocaleFlags));
    }
    if reserved.0 != 0 {
        return Err(unsupported(API, Kernel32Case::ReservedLocaleArgument));
    }
    if proc.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let call = |name: &str, given: u32| vec![Arg::Block(wide_bytes(name)), Arg::Value(given), Arg::Value(lparam.0)];
    let calls: Vec<Vec<Arg>> = if flags.0 == ALTERNATE {
        ALTERNATES.iter().map(|&(name, given)| call(name, given)).collect()
    } else {
        NAMED.iter().map(|named| call(named.name, kind_flags(named.kind))).collect()
    };
    Ok(series::each(proc, calls, OnZero::Stop, TRUE))
}
