//! 地域の情報 (kernel32 の `GetLocaleInfoA`・`GetThreadLocale`・`GetUserDefaultLCID`・
//! `GetSystemDefaultLangID`) と地域の列挙 (`EnumSystemLocalesA`)。
//!
//! 扱う地域は英語 (米国、0x0409) と日本語 (日本、0x0411) で、LOCALE_USER_DEFAULT と
//! LOCALE_SYSTEM_DEFAULT、スレッド・利用者・システムの既定の地域は実行の設定の既定の ANSI コードページの
//! 地域 (932 なら日本語、1252 なら英語) を指す。値は Windows 実機で測ったバイト ([`crate::win::kernel32::nls_table`]、
//! guest/nls.golden・guest/lcdump.golden)。画面の言語で変わる名前は英語の画面で測ったので、
//! 日本語の設定では扱わない。他の地域は、Visual C++ の C のランタイムの setlocale が列挙の呼び返しで読む 7 つの種類
//! だけを測った表 ([`installed`]、guest/locales.golden) で答える。

use crate::win::args::{DataLength, Flags, LocaleNumber, Number};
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
use crate::win::series::{self, OnZero};
use crate::win::api::{FALSE, TRUE};
use self::installed::{ALTERNATE_SORTS, INSTALLED, Installed, Name};
use crate::win::ThreadLocale;

mod installed;

/// 地域の情報の関数。
pub static APIS: [Api; 10] = [
    api!(Kernel32, "GetLocaleInfoA", portable get_locale_info_a),
    api!(Kernel32, "EnumSystemLocalesA", enum_system_locales_a),
    api!(Kernel32, "GetThreadLocale", get_thread_locale),
    api!(Kernel32, "SetThreadLocale", set_thread_locale),
    api!(Kernel32, "GetUserDefaultLCID", portable default_lcid),
    api!(Kernel32, "GetSystemDefaultLCID", default_lcid),
    api!(Kernel32, "GetSystemDefaultLangID", get_system_default_lang_id),
    api!(Kernel32, "GetUserDefaultLangID", get_system_default_lang_id),
    api!(Kernel32, "GetUserDefaultUILanguage", get_system_default_lang_id),
    api!(Kernel32, "GetSystemDefaultUILanguage", get_system_default_lang_id),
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
pub(super) const fn default_locale(ctx: &Ctx<'_, '_, Kernel32>) -> u32 {
    locale_of(ctx.core().code_page)
}

/// コードページの設定の地域。
///
/// # 契約
/// - 後: 932 (日本語) なら 0x0411、1252 (西欧) なら 0x0409 @kani(default_locale_of_code_page)
#[flux_rs::sig(fn(CodePage) -> u32{v: v == 0x0409 || v == 0x0411})]
pub(super) const fn locale_of(code_page: CodePage) -> u32 {
    match code_page {
        CodePage::Japanese => JA_JP,
        CodePage::Western => EN_US,
    }
}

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
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn wanted(value: u32) -> Option<Wanted> {
    let ansi = match value {
        0 | 0x400 | 0x800 | 0xC00 | 0x1000 => return Some(Wanted::Default),
        0xFFFF | 0x7_0409 => return Some(Wanted::Invalid),
        0x09 | 0x7F | 0x1_0407 => 1252,
        0x11 => 932,
        _ => installed::INSTALLED.iter().find(|locale| locale.lcid == value)?.ansi,
    };
    Some(Wanted::Locale(ThreadLocale { lcid: value, ansi }))
}

/// `SetThreadLocale(地域)`。
///
/// # 契約
/// - 拒む: [`wanted`] の拒む番号は `Unsupported`
/// - 後: 呼んだスレッドだけの地域を変えて TRUE (最後のエラーは変えない)。無い地域は ERROR_INVALID_PARAMETER で FALSE (地域は変わらない) @test(sake::guests thrlocale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (LocaleNumber,)) -> Result<Reply, End>)]
fn set_thread_locale(ctx: &mut Ctx<'_, '_, Kernel32>, (value,): (LocaleNumber,)) -> Result<Reply, End> {
    let locale = match wanted(value.0).ok_or(unsupported("SetThreadLocale", Kernel32Case::UnmeasuredThreadLocale))? {
        Wanted::Default => None,
        Wanted::Locale(locale) => Some(locale),
        Wanted::Invalid => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
    };
    let thread = ctx.thread();
    ctx.parts().1.set_thread_locale(thread, locale);
    Ok(Reply::Return(TRUE))
}

/// `GetThreadLocale`。
///
/// # 契約
/// - 拒む: なし
/// - 後: 呼んだスレッドに設定した地域、無ければ既定の地域 (最後のエラーは変えない) @test(sake::guests thrlocale::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
fn get_thread_locale(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(match ctx.core().thread_locale(ctx.thread()) {
        Some(locale) => locale.lcid,
        None => default_locale(ctx),
    }))
}

/// `GetUserDefaultLCID`・`GetSystemDefaultLCID` (利用者とシステムの既定は実行の設定の一つの地域)。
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

/// `GetSystemDefaultLangID`・`GetUserDefaultLangID`・`GetUserDefaultUILanguage`・`GetSystemDefaultUILanguage` (画面の言語は地域の言語と同じ設定の
/// 機械を真似る。日本語版 Windows 実機 guest/uilang.ja-golden は三つとも 0x0411)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 既定の地域の言語 (最後のエラーは変えない) @test(sake::guests lcdump::the_default_host_matches_windows) @test(sake::guests uilang_matches_japanese_windows) @test(sake::guests idealproc::the_default_host_matches_windows)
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
/// - 拒む: 英語 (米国)・日本語 (日本)・既定でない地域、測っていない種類、数で返せない種類、測っていない形の問い合わせ (無い種類や最後のエラーを 0 にする名前の、長さだけ・足りない場所・数で)、書けない場所は `Unsupported`
/// - 後: 長さ 0 なら 0 で終わる文字列の長さ、足りれば書いてその長さ、足りなければ (文字列は入るだけ書いて) 0 と ERROR_INSUFFICIENT_BUFFER。LOCALE_RETURN_NUMBER は DWORD の数を書いて 4。無い種類は 0 と ERROR_INVALID_FLAGS。英語の地域の表示の名前は書いた後で最後のエラーを 0 にする @test(sake::guests nls::the_default_host_matches_windows) @test(sake::guests lcdump::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (LocaleNumber, Number, Va, DataLength)) -> Result<Reply, End>)]
fn get_locale_info_a(ctx: &mut Ctx<'_, '_, Kernel32>, (locale, kind, out, len): (LocaleNumber, Number, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "GetLocaleInfoA";
    let number = kind.0 & LOCALE_RETURN_NUMBER != 0;
    let base = kind.0 & !(LOCALE_RETURN_NUMBER | LOCALE_NOUSEROVERRIDE);
    let code_page = ctx.core().code_page;
    let japanese = match locale.0 {
        EN_US => false,
        JA_JP => true,
        default if DEFAULTS.contains(&default) => code_page == CodePage::Japanese,
        other => {
            let region = INSTALLED.iter().find(|region| region.lcid == other).ok_or(unsupported(API, Kernel32Case::OtherRegion))?;
            let text = installed_value(region, base, code_page)?;
            return answer(ctx, base, number, &text, false, out.get(), len.0);
        }
    };
    let entry = locale_entry(base, japanese, code_page).ok_or(unsupported(API, Kernel32Case::UnmeasuredKind))?;
    let (text, clears) = match entry {
        Entry::Value(text) => (text, false),
        Entry::ClearsError(text) => (text, true),
        Entry::InvalidFlags if len.0 == 0 || number => return Err(unsupported(API, Kernel32Case::MissingKindQuery)),
        Entry::InvalidFlags => return ctx.fail(WinError::INVALID_FLAGS, 0),
    };
    answer(ctx, base, number, text, clears, out.get(), len.0)
}

/// 種類 `base` の値 `text` (0 で終わるバイト) を書く。
///
/// # 契約
/// - 拒む: 数で返せない種類、最後のエラーを 0 にする名前の長さだけ・足りない場所・数での問い合わせ、書けない場所は `Unsupported`
/// - 後: 長さ 0 なら 0 で終わる文字列の長さ、足りれば書いてその長さ、足りなければ (文字列は入るだけ書いて) 0 と ERROR_INSUFFICIENT_BUFFER。数なら DWORD を書いて 4。`clears` なら書いた後で最後のエラーを 0 にする @test(sake::guests nls::the_default_host_matches_windows) @test(sake::guests locales::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの番地と長さはどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, bool, &[u8], bool, u32, u32) -> Result<Reply, End>)]
fn answer(ctx: &mut Ctx<'_, '_, Kernel32>, base: u32, number: bool, text: &[u8], clears: bool, out: u32, len: u32) -> Result<Reply, End> {
    const API: &str = "GetLocaleInfoA";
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
        ctx.set_last_error(WinError::code::<0>())?;
    }
    Ok(Reply::Return(need))
}

/// 表の地域 `region` の種類 `base` の値を、既定の ANSI コードページ `code_page` の 0 で終わるバイトで。
///
/// # 契約
/// - 拒む: 表の 7 つの種類の他は `Unsupported` (UnmeasuredKindInRegion)
/// - 後: LOCALE_ILANGUAGE は番号の下の 16 ビットの 4 桁の小文字の 16 進、コードページは 10 進、略称と英語の名前は表のバイト (地域にコードページが無い名前は `code_page` で測ったもの) @test(sake::guests locales::the_default_host_matches_windows) @kani(installed_region_values)
///
/// 篩型で絞らない: 種類はどの値でも (表と比べるだけ)
fn installed_value(region: &Installed, base: u32, code_page: CodePage) -> Result<Vec<u8>, End> {
    let name = |name: Name| match (name, code_page) {
        (Name::Fixed(bytes), _) | (Name::BySystem { western: bytes, .. }, CodePage::Western) | (Name::BySystem { japanese: bytes, .. }, CodePage::Japanese) => bytes.to_vec(),
    };
    let mut bytes = match base {
        0x0001 => hex4(region.lcid).to_vec(),
        0x0003 => region.language_abbrev.to_vec(),
        0x0007 => region.country_abbrev.to_vec(),
        0x000B => region.oem.to_string().into_bytes(),
        0x1004 => region.ansi.to_string().into_bytes(),
        0x1001 => name(region.language),
        0x1002 => name(region.country),
        _ => return Err(unsupported("GetLocaleInfoA", Kernel32Case::UnmeasuredKindInRegion)),
    };
    bytes.push(0);
    Ok(bytes)
}

/// 番号 `lcid` の下の 16 ビットの 4 桁の小文字の 16 進 (LOCALE_ILANGUAGE)。
///
/// # 契約
/// - 後: 上の桁から順に、各 4 ビットの 0-9a-f @kani(installed_region_values)
fn hex4(lcid: u32) -> [u8; 4] {
    let [low, high, _, _] = lcid.to_le_bytes();
    let digit = |nibble: u8| match nibble & 0xF {
        decimal @ 0..=9 => b'0'.wrapping_add(decimal),
        // b'W' は b'a' より 10 小さい。
        letter => b'W'.wrapping_add(letter),
    };
    [digit(high >> 4), digit(high), digit(low >> 4), digit(low)]
}

/// EnumSystemLocalesA の旗の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Listing {
    /// LCID_INSTALLED の地域 (LCID_SUPPORTED と 0 も同じ)。
    Installed,
    /// LCID_ALTERNATE_SORTS の地域。
    AlternateSorts,
    /// 呼ばずに FALSE と ERROR_INVALID_FLAGS。
    Refused,
    /// 測っていない。
    Unmeasured,
}

/// LCID_INSTALLED・LCID_SUPPORTED・LCID_ALTERNATE_SORTS。
const LCID_INSTALLED: u32 = 1;
const LCID_SUPPORTED: u32 = 2;
const LCID_ALTERNATE_SORTS: u32 = 4;

/// 旗 `flags` の列挙。Windows 実機 (guest/locales.golden) は 0・LCID_INSTALLED・LCID_SUPPORTED で同じ地域を、
/// LCID_ALTERNATE_SORTS で並べ方の違う地域を渡し、LCID_INSTALLED | LCID_SUPPORTED と 8 は断る。
///
/// # 契約
/// - 後: 0・1・2 は Installed、4 は AlternateSorts、3 と 8 は Refused、他は Unmeasured @kani(locale_listing_flags)
///
/// 篩型で絞らない: 旗はどの値でも (表と比べるだけ)
const fn listing(flags: u32) -> Listing {
    match flags {
        0 | LCID_INSTALLED | LCID_SUPPORTED => Listing::Installed,
        LCID_ALTERNATE_SORTS => Listing::AlternateSorts,
        3 | 8 => Listing::Refused,
        _ => Listing::Unmeasured,
    }
}

/// `EnumSystemLocalesA`。
///
/// # 契約
/// - 拒む: 呼び戻しが NULL か測っていない旗は `Unsupported`
/// - 後: [`listing`] が断れば FALSE と ERROR_INVALID_FLAGS。さもなければ地域の番号を 8 桁の小文字の 16 進の文字列にして表の順に一つずつ呼び戻しへ渡し、0 が返るか尽きれば TRUE。最後のエラーは変えない @test(sake::guests locales::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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

/// 日本語の設定の地域の値の性質: 画面の言語で変わる種類は [`JAPANESE_SCREEN`] の値、他は [`TABLE`] と同じ。書く値は
/// どれも 0 で終わる。
///
/// # 契約
/// - 後: 性質が成り立たなければ panic する @test(japanese_screen_names_come_first)
///
/// 篩型で絞らない: 種類はどの値でも (表を引いて比べるだけ)
#[cfg(any(test, kani))]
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

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
