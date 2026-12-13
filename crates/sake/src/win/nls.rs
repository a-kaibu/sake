//! 地域の情報 (kernel32 の `GetLocaleInfoA`・`GetThreadLocale`・`GetUserDefaultLCID`・
//! `GetSystemDefaultLangID`)。
//!
//! 扱う地域は英語 (米国、0x0409) と日本語 (日本、0x0411) で、LOCALE_USER_DEFAULT と
//! LOCALE_SYSTEM_DEFAULT、スレッド・利用者・システムの既定の地域は実行の設定の既定の ANSI コードページの
//! 地域 (932 なら日本語、1252 なら英語) を指す。値は Windows 実機で測ったバイト ([`super::nls_table`]、
//! guest/nls.golden・guest/lcdump.golden)。画面の言語で変わる名前は英語の画面で測ったので、
//! 日本語の設定では扱わない。

use super::api::{Api, At, api, unsupported};
use super::error::WinError;
use super::nls_table::{Entry, TABLE};
use super::{Env, Reply, Windows};
use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;

/// 地域の情報の関数。
pub static APIS: [Api; 4] = [
    api!("kernel32", "GetLocaleInfoA", get_locale_info_a, 4),
    api!("kernel32", "GetThreadLocale", default_lcid, 0),
    api!("kernel32", "GetUserDefaultLCID", default_lcid, 0),
    api!("kernel32", "GetSystemDefaultLangID", get_system_default_lang_id, 0),
];

/// LOCALE_USER_DEFAULT・LOCALE_SYSTEM_DEFAULT。
const DEFAULTS: [u32; 2] = [0x0400, 0x0800];
/// 英語 (米国) と日本語 (日本)。
const EN_US: u32 = 0x0409;
const JA_JP: u32 = 0x0411;
/// 数で返す (LOCALE_RETURN_NUMBER)。
const LOCALE_RETURN_NUMBER: u32 = 0x2000_0000;
/// 利用者の上書きを使わない (LOCALE_NOUSEROVERRIDE)。sake に上書きは無いので同じ値。
const LOCALE_NOUSEROVERRIDE: u32 = 0x8000_0000;
/// 数で返せると測った種類と、その値の文字列の基数 (ILANGUAGE は 16 進、コードページは 10 進)。
const NUMBERS: [(u32, u32); 4] = [(0x0001, 16), (0x000B, 10), (0x1004, 10), (0x1011, 10)];
/// 画面の言語で変わる名前 (LOCALE_SLOCALIZEDDISPLAYNAME・LOCALE_SLOCALIZEDCOUNTRYNAME・
/// LOCALE_SLOCALIZEDLANGUAGENAME)。
const LOCALIZED: [u32; 3] = [0x0002, 0x0006, 0x006F];

/// 実行の設定の既定の地域。
///
/// # 契約
/// - 前: なし
/// - 後: 932 の設定なら日本語 (日本)、他は英語 (米国)
pub(crate) fn default_locale(win: &Windows) -> u32 {
    match win.code_page {
        CodePage::Japanese => JA_JP,
        CodePage::Western => EN_US,
    }
}

/// `GetThreadLocale` と `GetUserDefaultLCID` (スレッドの地域は変えられないので利用者の既定と同じ)。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 既定の地域 (最後のエラーは変えない) @test(sake::lcdump lcdump::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn default_lcid(win: &mut Windows, _: &mut Env<'_>, _: At, []: [u32; 0]) -> Result<Reply, End> {
    Ok(Reply::Return(default_locale(win)))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 既定の地域の言語 (最後のエラーは変えない) @test(sake::lcdump lcdump::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn get_system_default_lang_id(win: &mut Windows, _: &mut Env<'_>, _: At, []: [u32; 0]) -> Result<Reply, End> {
    Ok(Reply::Return(default_locale(win) & 0xFFFF))
}

/// 地域の情報を書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 英語 (米国)・日本語 (日本)・既定でない地域、測っていない種類、数で返せない種類、日本語の設定での画面の言語で変わる名前、測っていない形の問い合わせ (無い種類や最後のエラーを 0 にする名前の、長さだけ・足りない場所・数で)、書けない場所は `Unsupported`
/// - 後: 長さ 0 なら 0 で終わる文字列の長さ、足りれば書いてその長さ、足りなければ (文字列は入るだけ書いて) 0 と ERROR_INSUFFICIENT_BUFFER。LOCALE_RETURN_NUMBER は DWORD の数を書いて 4。無い種類は 0 と ERROR_INVALID_FLAGS。英語の地域の表示の名前は書いた後で最後のエラーを 0 にする @test(sake::nls nls::the_default_host_matches_windows) @test(sake::lcdump lcdump::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 書くか最後のエラーを書く途中で止まる
fn get_locale_info_a(win: &mut Windows, env: &mut Env<'_>, at: At, [locale, kind, out, len]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "GetLocaleInfoA";
    let japanese = match locale {
        EN_US => false,
        JA_JP => true,
        default if DEFAULTS.contains(&default) => win.code_page == CodePage::Japanese,
        _ => return Err(unsupported(API, "英語 (米国)・日本語 (日本)・既定でない地域")),
    };
    let number = kind & LOCALE_RETURN_NUMBER != 0;
    let base = kind & !(LOCALE_RETURN_NUMBER | LOCALE_NOUSEROVERRIDE);
    if LOCALIZED.contains(&base) && win.code_page == CodePage::Japanese {
        return Err(unsupported(API, "画面の言語で変わる名前 (日本語の設定)"));
    }
    let (_, english, japan) = TABLE.iter().find(|(candidate, _, _)| *candidate == base).ok_or(unsupported(API, "測っていない種類"))?;
    let (text, clears) = match if japanese { *japan } else { *english } {
        Entry::Value(text) => (text, false),
        Entry::ClearsError(text) => (text, true),
        Entry::InvalidFlags if len == 0 || number => return Err(unsupported(API, "無い種類の、長さだけの問い合わせか数での問い合わせ")),
        Entry::InvalidFlags => return win.fail(env, at.thread, WinError::INVALID_FLAGS, 0),
    };
    let bytes = if number {
        let (_, radix) = NUMBERS.iter().find(|(candidate, _)| *candidate == base).ok_or(unsupported(API, "数で返せない種類"))?;
        let digits = text.strip_suffix(&[0]).and_then(|digits| core::str::from_utf8(digits).ok()).ok_or(super::state("数の種類の値"))?;
        let value = u32::from_str_radix(digits, *radix).map_err(|_| super::state("数の種類の値"))?;
        value.to_le_bytes().to_vec()
    } else {
        text.to_vec()
    };
    if clears && (number || len < u32::try_from(bytes.len()).map_err(|_| super::state("地域の情報の長さ"))?) {
        return Err(unsupported(API, "最後のエラーを 0 にする名前の、長さだけの問い合わせ・足りない場所・数での問い合わせ"));
    }
    let need = u32::try_from(bytes.len()).map_err(|_| super::state("地域の情報の長さ"))?;
    if len == 0 {
        return Ok(Reply::Return(need));
    }
    // 実機は NULL の場所 (長さが 0 でない) をエラーで返し、野性は検証せず access violation (membad プローブの localeinfo.*)。
    if out == 0 {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    if len < need {
        // Windows 実機は文字列なら場所に入るだけ書いてから失敗し、LOCALE_RETURN_NUMBER なら何も書かない。
        if !number {
            let part = bytes.get(..usize::try_from(len).map_err(|_| super::state("場所の長さ"))?).ok_or(super::state("場所の長さ"))?;
            if let Err(reply) = crate::win::api::write_guest(win, env, at, out, part)? {
                return Ok(reply);
            }
        }
        return win.fail(env, at.thread, WinError::INSUFFICIENT_BUFFER, 0);
    }
    if let Err(reply) = crate::win::api::write_guest(win, env, at, out, &bytes)? {
        return Ok(reply);
    }
    if clears {
        win.set_last_error(env, at.thread, WinError(0))?;
    }
    Ok(Reply::Return(need))
}
