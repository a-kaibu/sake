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
use crate::win::kernel32::nls_table::{Entry, JAPANESE_SCREEN, TABLE};
use crate::win::Reply;
use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 地域の情報の関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "GetLocaleInfoA", get_locale_info_a),
    api!(Kernel32, "GetThreadLocale", default_lcid),
    api!(Kernel32, "GetUserDefaultLCID", default_lcid),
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

/// 実行の設定の既定の地域。
///
/// # 契約
/// - 後: 932 の設定なら日本語 (日本)、他は英語 (米国)
///
/// 篩型で絞らない: 整数を受け取らず、返す語はどの値でも (欄を返すだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>) -> u32)]
const fn default_locale(ctx: &Ctx<'_, '_, Kernel32>) -> u32 {
    match ctx.core().code_page {
        CodePage::Japanese => JA_JP,
        CodePage::Western => EN_US,
    }
}

/// `GetThreadLocale` と `GetUserDefaultLCID` (スレッドの地域は変えられないので利用者の既定と同じ)。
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

/// 種類 `kind` の値。日本語の設定 (画面の言語も日本語) では [`JAPANESE_SCREEN`] が先。
///
/// # 契約
/// - 拒む: 測っていない種類なら `None`
/// - 後: `japanese` なら日本語 (日本)、他は英語 (米国) の値 @test(sake::guests lcdump::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, bool, CodePage) -> Option<Entry>)]
pub(in crate::win) fn locale_entry(kind: u32, japanese: bool, code_page: CodePage) -> Option<Entry> {
    let screen = match code_page {
        CodePage::Japanese => JAPANESE_SCREEN.as_slice(),
        CodePage::Western => &[],
    };
    let (_, english, japan) = screen.iter().chain(TABLE.iter()).find(|(candidate, _, _)| *candidate == kind)?;
    Some(if japanese { *japan } else { *english })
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
    let entry = locale_entry(base, japanese, ctx.core().code_page).ok_or(unsupported(API, Kernel32Case::UnmeasuredKind))?;
    let (text, clears) = match entry {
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

/// 日本語の設定の地域の値の性質: 画面の言語で変わる種類は [`JAPANESE_SCREEN`] の値、他は [`TABLE`] と同じ。書く値は
/// どれも 0 で終わる。
///
/// # 契約
/// - 後: 性質が成り立たなければ panic する @test(japanese_screen_names_come_first)
///
/// 篩型で絞らない: 種類はどの値でも (表を引いて比べるだけ)
#[cfg(any(test, kani))]
#[flux_rs::spec(fn(u32, bool))]
fn japanese_screen_holds(kind: u32, japanese: bool) {
    let found = locale_entry(kind, japanese, CodePage::Japanese);
    let expected = JAPANESE_SCREEN.iter().chain(TABLE.iter()).find(|(candidate, _, _)| *candidate == kind).map(|(_, english, japan)| if japanese { *japan } else { *english });
    assert_eq!(found, expected);
    if JAPANESE_SCREEN.iter().all(|(candidate, _, _)| *candidate != kind) {
        assert_eq!(found, locale_entry(kind, japanese, CodePage::Western));
    }
    if let Some(Entry::Value(text) | Entry::ClearsError(text)) = found {
        assert_eq!(text.last(), Some(&0));
    }
}

#[cfg(test)]
mod tests {
    /// 測った全ての種類と、表に無い種類で、日本語の設定の地域の値の性質が成り立つ (Kani の
    /// `kernel32_japanese_screen_names` と同じ性質)。
    #[test]
    fn japanese_screen_names_come_first() {
        for kind in (0..=0x0080).chain(0x1000..=0x1020) {
            for japanese in [false, true] {
                super::japanese_screen_holds(kind, japanese);
            }
        }
    }
}

#[cfg(kani)]
mod proofs;
