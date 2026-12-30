//! スレッドと利用者の既定の地域の番号 (`GetThreadLocale`・`SetThreadLocale`・`GetUserDefaultLCID`・`GetSystemDefaultLangID`)。

use sake_winapi::args::LocaleNumber;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{Localed, refused};
use crate::cases::Kernel32Case;
use crate::codepage::CodePage;
use crate::counts::Word;
use crate::locale::ThreadLocale;
use crate::locale::installed::INSTALLED;

#[cfg(kani)]
mod proofs;

/// コードページの設定の地域。
///
/// # 契約
/// - 後: 932 (日本語) なら 0x0411、1252 (西欧) なら 0x0409 @kani(default_locale_of_code_page) @test(thread_locales_round_trip)
#[flux_rs::sig(fn(CodePage) -> u32{v: v == 0x0409 || v == 0x0411})]
#[must_use]
pub const fn locale_of(code_page: CodePage) -> u32 {
    match code_page {
        CodePage::Japanese => JA_JP,
        CodePage::Western => EN_US,
    }
}

/// 英語 (米国) と日本語 (日本)。
const EN_US: u32 = 0x0409;
const JA_JP: u32 = 0x0411;

/// SetThreadLocale に渡した番号の指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wanted {
    /// 実行の設定の地域に戻す。
    Default,
    /// その地域を設定する。
    Locale(ThreadLocale),
    /// 無い地域。
    Invalid,
}

/// SetThreadLocale の番号 `value` を引く (guest/thrlocale.golden)。
///
/// # 契約
/// - 拒む: 測った番号と地域の表に無い番号は `None`
/// - 後: 0 と利用者・システム・独自の既定の名前は既定に戻す。測った中立の地域・不変の地域・並べ方の指定と、表の地域は設定する。測った無い番号は無効 @test(sake::guests thrlocale::the_default_host_matches_windows)
fn wanted(value: u32) -> Option<Wanted> {
    let ansi = match value {
        0 | 0x400 | 0x800 | 0xC00 | 0x1000 => return Some(Wanted::Default),
        0xFFFF | 0x7_0409 => return Some(Wanted::Invalid),
        0x09 | 0x7F | 0x1_0407 => 1252,
        0x11 => 932,
        _ => INSTALLED.iter().find(|locale| locale.lcid == value)?.ansi,
    };
    Some(Wanted::Locale(ThreadLocale { lcid: value, ansi }))
}

/// `SetThreadLocale(地域)`。
///
/// # Errors
///
/// 測っていない番号は扱わない。
///
/// # 契約
/// - 後: 呼んだスレッドだけの地域を変えて TRUE (最後のエラーは変えない)。無い地域は ERROR_INVALID_PARAMETER で FALSE (地域は変わらない) @test(thread_locales_round_trip) @test(sake::guests thrlocale::the_default_host_matches_windows)
pub fn set_thread_locale(state: Localed<'_>, (value,): (LocaleNumber,)) -> Result<Answer, Halt> {
    let locale = match wanted(value.0).ok_or(refused(Kernel32Case::UnmeasuredThreadLocale))? {
        Wanted::Default => None,
        Wanted::Locale(locale) => Some(locale),
        Wanted::Invalid => return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)),
    };
    if let Some(own) = state.own {
        *own = locale;
    }
    Ok(Answer::new(TRUE))
}

/// `GetThreadLocale`。
///
/// # Errors
///
/// 無い。
///
/// # 契約
/// - 後: 呼んだスレッドに設定した地域、無ければ既定の地域 (最後のエラーは変えない) @test(thread_locales_round_trip) @test(sake::guests thrlocale::the_default_host_matches_windows)
pub fn get_thread_locale(state: Localed<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(match state.own.and_then(|own| *own) {
        Some(locale) => locale.lcid,
        None => locale_of(state.code_page),
    }))
}

/// `GetUserDefaultLCID`・`GetSystemDefaultLCID` (利用者とシステムの既定は実行の設定の一つの地域)。
///
/// # Errors
///
/// 無い。
///
/// # 契約
/// - 後: 既定の地域 (最後のエラーは変えない) @test(thread_locales_round_trip) @test(sake::guests lcdump::the_default_host_matches_windows)
pub const fn default_lcid(state: Localed<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(locale_of(state.code_page)))
}

/// `GetSystemDefaultLangID`・`GetUserDefaultLangID`・`GetUserDefaultUILanguage`・`GetSystemDefaultUILanguage` (画面の言語は地域の言語と同じ設定の
/// 機械を真似る。日本語版 Windows 実機 guest/uilang.ja-golden は三つとも 0x0411)。
///
/// # Errors
///
/// 無い。
///
/// # 契約
/// - 後: 既定の地域の言語 (最後のエラーは変えない) @test(thread_locales_round_trip) @test(sake::guests lcdump::the_default_host_matches_windows) @test(sake::guests japan::uilang::the_japanese_host_matches_windows) @test(sake::guests idealproc::the_default_host_matches_windows)
pub const fn get_system_default_lang_id(state: Localed<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(Word(locale_of(state.code_page)).low()))
}
