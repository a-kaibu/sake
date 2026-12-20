//! 地域の情報 (kernel32 の `GetLocaleInfoA`・`GetThreadLocale`・`GetUserDefaultLCID`・
//! `GetSystemDefaultLangID`)。
//!
//! 扱う地域は英語 (米国、0x0409) と日本語 (日本、0x0411) で、LOCALE_USER_DEFAULT と
//! LOCALE_SYSTEM_DEFAULT、スレッド・利用者・システムの既定の地域は実行の設定の既定の ANSI コードページの
//! 地域 (932 なら日本語、1252 なら英語) を指す。値は Windows 実機で測ったバイト ([`crate::win::kernel32::nls_table`]、
//! guest/nls.golden・guest/lcdump.golden)。画面の言語で変わる名前は英語の画面で測ったので、
//! 日本語の設定では扱わない。

use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::error::WinError;
use crate::win::kernel32::nls_table::{Entry, TABLE};
use crate::win::Reply;
use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 地域の情報の関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "GetLocaleInfoA", get_locale_info_a),
    api!(Kernel32, "GetThreadLocale", default_lcid),
    api!(Kernel32, "GetUserDefaultLCID", default_lcid),
    api!(Kernel32, "GetSystemDefaultLCID", default_lcid),
    api!(Kernel32, "GetSystemDefaultLangID", get_system_default_lang_id),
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
/// - 後: 932 の設定なら日本語 (日本)、他は英語 (米国)
///
/// 篩型で絞らない: 整数を受け取らず、返す語はどの値でも (欄を返すだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>) -> u32)]
const fn default_locale(ctx: &Ctx<'_, '_, Kernel32>) -> u32 {
    locale_of(ctx.core().code_page)
}

/// コードページの設定の地域。
///
/// # 契約
/// - 後: 932 (日本語) なら 0x0411、1252 (西欧) なら 0x0409 @kani(default_locale_of_code_page)
#[flux_rs::sig(fn(CodePage) -> u32{v: v == 0x0409 || v == 0x0411})]
const fn locale_of(code_page: CodePage) -> u32 {
    match code_page {
        CodePage::Japanese => JA_JP,
        CodePage::Western => EN_US,
    }
}

/// `GetThreadLocale`・`GetUserDefaultLCID`・`GetSystemDefaultLCID` (スレッドの地域は変えられず、利用者とシステムの既定は
/// 実行の設定の一つの地域なので、どれも同じ)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 既定の地域 (最後のエラーは変えない) @test(sake::guests lcdump::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
const fn default_lcid(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(default_locale(ctx)))
}

/// # 契約
/// - 拒む: なし
/// - 後: 既定の地域の言語 (最後のエラーは変えない) @test(sake::guests lcdump::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
const fn get_system_default_lang_id(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(default_locale(ctx) & 0xFFFF))
}

/// 地域の情報を書く。
///
/// # 契約
/// - 拒む: 英語 (米国)・日本語 (日本)・既定でない地域、測っていない種類、数で返せない種類、日本語の設定での画面の言語で変わる名前、測っていない形の問い合わせ (無い種類や最後のエラーを 0 にする名前の、長さだけ・足りない場所・数で)、書けない場所は `Unsupported`
/// - 後: 長さ 0 なら 0 で終わる文字列の長さ、足りれば書いてその長さ、足りなければ (文字列は入るだけ書いて) 0 と ERROR_INSUFFICIENT_BUFFER。LOCALE_RETURN_NUMBER は DWORD の数を書いて 4。無い種類は 0 と ERROR_INVALID_FLAGS。英語の地域の表示の名前は書いた後で最後のエラーを 0 にする @test(sake::guests nls::the_default_host_matches_windows) @test(sake::guests lcdump::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_locale_info_a(ctx: &mut Ctx<'_, '_, Kernel32>, (locale, kind, out, len): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetLocaleInfoA";
    let japanese = match locale {
        EN_US => false,
        JA_JP => true,
        default if DEFAULTS.contains(&default) => ctx.core().code_page == CodePage::Japanese,
        _ => return Err(unsupported(API, Kernel32Case::OtherRegion)),
    };
    let number = kind & LOCALE_RETURN_NUMBER != 0;
    let base = kind & !(LOCALE_RETURN_NUMBER | LOCALE_NOUSEROVERRIDE);
    if LOCALIZED.contains(&base) && ctx.core().code_page == CodePage::Japanese {
        return Err(unsupported(API, Kernel32Case::LocalizedName));
    }
    let (_, english, japan) = TABLE.iter().find(|(candidate, _, _)| *candidate == base).ok_or(unsupported(API, Kernel32Case::UnmeasuredKind))?;
    let (text, clears) = match if japanese { *japan } else { *english } {
        Entry::Value(text) => (text, false),
        Entry::ClearsError(text) => (text, true),
        Entry::InvalidFlags if len == 0 || number => return Err(unsupported(API, Kernel32Case::MissingKindQuery)),
        Entry::InvalidFlags => return ctx.fail(WinError::INVALID_FLAGS, 0),
    };
    let bytes = if number {
        let (_, radix) = NUMBERS.iter().find(|(candidate, _)| *candidate == base).ok_or(unsupported(API, Kernel32Case::KindNotNumeric))?;
        let digits = text.strip_suffix(&[0]).and_then(|digits| core::str::from_utf8(digits).ok()).ok_or(crate::win::state("数の種類の値"))?;
        let value = u32::from_str_radix(digits, *radix).map_err(|_| crate::win::state("数の種類の値"))?;
        value.to_le_bytes().to_vec()
    } else {
        text.to_vec()
    };
    if clears && (number || len < u32::try_from(bytes.len()).map_err(|_| crate::win::state("地域の情報の長さ"))?) {
        return Err(unsupported(API, Kernel32Case::ZeroingNameQuery));
    }
    let need = u32::try_from(bytes.len()).map_err(|_| crate::win::state("地域の情報の長さ"))?;
    if len == 0 {
        return Ok(Reply::Return(need));
    }
    if len < need {
        // Windows 実機は文字列なら場所に入るだけ書いてから失敗し、LOCALE_RETURN_NUMBER なら何も書かない。
        if !number {
            let part = bytes.get(..usize::try_from(len).map_err(|_| crate::win::state("場所の長さ"))?).ok_or(crate::win::state("場所の長さ"))?;
            abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), part).or_fault()?.map_err(|_| unsupported(API, Kernel32Case::UnwritablePlace))?;
        }
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &bytes).or_fault()?.map_err(|_| unsupported(API, Kernel32Case::UnwritablePlace))?;
    if clears {
        ctx.set_last_error(WinError(0))?;
    }
    Ok(Reply::Return(need))
}

#[cfg(kani)]
mod proofs;
