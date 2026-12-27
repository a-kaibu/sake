//! `GetLocaleInfoA` と、地域の列挙の旗。
//!
//! 扱う地域は英語 (米国、0x0409) と日本語 (日本、0x0411) で、LOCALE_USER_DEFAULT と
//! LOCALE_SYSTEM_DEFAULT、スレッド・利用者・システムの既定の地域は実行の設定の既定の ANSI コードページの
//! 地域 (932 なら日本語、1252 なら英語) を指す。値は Windows 実機で測ったバイト ([`crate::locale::entries`]、
//! guest/nls.golden・guest/lcdump.golden)。画面の言語で変わる名前は英語の画面で測ったので、
//! 日本語の設定では扱わない。他の地域は、Visual C++ の C のランタイムの setlocale が列挙の呼び返しで読む 7 つの種類
//! だけを測った表 ([`crate::locale::installed`]、guest/locales.golden) で答える。

use sake_winapi::args::{DataLength, LocaleNumber, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, OrFault, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Localed, broken, refused};
use crate::cases::Kernel32Case;
use crate::codepage::CodePage;
use crate::counts::Hex4;
use crate::locale::entries::{Entry, JAPANESE_SCREEN, TABLE};
use crate::locale::installed::{INSTALLED, Installed, Name};
use crate::thread::frames::Clear;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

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

/// 種類 `kind` の値。日本語の設定 (画面の言語も日本語) では [`JAPANESE_SCREEN`] が先。
///
/// # 契約
/// - 拒む: 測っていない種類なら `None`
/// - 後: `japanese` なら日本語 (日本)、他は英語 (米国) の値 @test(sake::guests lcdump::the_default_host_matches_windows)
fn locale_entry(kind: u32, japanese: bool, code_page: CodePage) -> Option<Entry> {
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
pub fn get_locale_info_a(state: Localed<'_>, (locale, kind, out, len): (LocaleNumber, Number, Va, DataLength)) -> Result<Answer, Halt> {
    let number = kind.0 & LOCALE_RETURN_NUMBER != 0;
    let base = Clear { flags: kind.0, mask: LOCALE_RETURN_NUMBER | LOCALE_NOUSEROVERRIDE }.apply();
    let code_page = state.code_page;
    let japanese = match locale.0 {
        EN_US => false,
        JA_JP => true,
        default if DEFAULTS.contains(&default) => code_page == CodePage::Japanese,
        other => {
            let region = INSTALLED.iter().find(|region| region.lcid == other).ok_or(refused(Kernel32Case::OtherRegion))?;
            let text = installed_value(region, base, code_page)?;
            return answer(state.guest, Query { base, number, clears: false }, &text, (out, len.0));
        }
    };
    let entry = locale_entry(base, japanese, code_page).ok_or(refused(Kernel32Case::UnmeasuredKind))?;
    let (text, clears) = match entry {
        Entry::Value(text) => (text, false),
        Entry::ClearsError(text) => (text, true),
        Entry::InvalidFlags if len.0 == 0 || number => return Err(refused(Kernel32Case::MissingKindQuery)),
        Entry::InvalidFlags => return Ok(Answer::fail(WinError::INVALID_FLAGS, 0)),
    };
    answer(state.guest, Query { base, number, clears }, text, (out, len.0))
}

/// 値の問い合わせ方。
#[derive(Clone, Copy)]
struct Query {
    /// 旗を除いた種類。
    base: u32,
    /// 数で問う (LOCALE_RETURN_NUMBER)。
    number: bool,
    /// 成功の後で最後のエラーを 0 にする。
    clears: bool,
}

/// 種類 `base` の値 `text` (0 で終わるバイト) を書く。
///
/// # 契約
/// - 拒む: 数で返せない種類、最後のエラーを 0 にする名前の長さだけ・足りない場所・数での問い合わせ、書けない場所は `Unsupported`
/// - 後: 長さ 0 なら 0 で終わる文字列の長さ、足りれば書いてその長さ、足りなければ (文字列は入るだけ書いて) 0 と ERROR_INSUFFICIENT_BUFFER。数なら DWORD を書いて 4。`clears` なら書いた後で最後のエラーを 0 にする @test(sake::guests nls::the_default_host_matches_windows) @test(sake::guests locales::the_default_host_matches_windows)
fn answer(mut guest: Guest<'_>, Query { base, number, clears }: Query, text: &[u8], (out, len): (Va, u32)) -> Result<Answer, Halt> {
    let bytes = if number {
        let (_, radix) = NUMBERS.iter().find(|(candidate, _)| *candidate == base).ok_or(refused(Kernel32Case::KindNotNumeric))?;
        let digits = text.strip_suffix(&[0]).and_then(|digits| core::str::from_utf8(digits).ok()).ok_or(broken("数の種類の値"))?;
        let value = u32::from_str_radix(digits, *radix).map_err(|_| broken("数の種類の値"))?;
        value.to_le_bytes().to_vec()
    } else {
        text.to_vec()
    };
    let need = u32::try_from(bytes.len()).map_err(|_| broken("地域の情報の長さ"))?;
    if clears && (number || len < need) {
        return Err(refused(Kernel32Case::ZeroingNameQuery));
    }
    if len == 0 {
        return Ok(Answer::new(need));
    }
    if len < need {
        // Windows 実機は文字列なら場所に入るだけ書いてから失敗し、LOCALE_RETURN_NUMBER なら何も書かない。
        if !number {
            let part = bytes.get(..usize::try_from(len).map_err(|_| broken("場所の長さ"))?).ok_or(broken("場所の長さ"))?;
            guest.write(out, part).or_fault()?.map_err(|_| refused(Kernel32Case::UnwritablePlace))?;
        }
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
    }
    guest.write(out, &bytes).or_fault()?.map_err(|_| refused(Kernel32Case::UnwritablePlace))?;
    Ok(if clears { Answer::fail(WinError::code::<0>(), need) } else { Answer::new(need) })
}

/// 表の地域 `region` の種類 `base` の値を、既定の ANSI コードページ `code_page` の 0 で終わるバイトで。
///
/// # 契約
/// - 拒む: 表の 7 つの種類の他は `Unsupported` (UnmeasuredKindInRegion)
/// - 後: LOCALE_ILANGUAGE は番号の下の 16 ビットの 4 桁の小文字の 16 進、コードページは 10 進、略称と英語の名前は表のバイト (地域にコードページが無い名前は `code_page` で測ったもの) @test(sake::guests locales::the_default_host_matches_windows) @kani(installed_region_values)
pub(in crate::locale) fn installed_value(region: &Installed, base: u32, code_page: CodePage) -> Result<Vec<u8>, Halt> {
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
        _ => return Err(refused(Kernel32Case::UnmeasuredKindInRegion)),
    };
    bytes.push(0);
    Ok(bytes)
}

/// 番号 `lcid` の下の 16 ビットの 4 桁の小文字の 16 進 (LOCALE_ILANGUAGE)。
///
/// # 契約
/// - 後: 上の桁から順に、各 4 ビットの 0-9a-f @kani(installed_region_values)
fn hex4(lcid: u32) -> [u8; 4] {
    Hex4(lcid).digits()
}

/// EnumSystemLocalesA の旗の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listing {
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
/// - 後: 0・1・2 は Installed、4 は AlternateSorts、3 と 8 は Refused、他は Unmeasured @kani(locale_listing_flags) @test(listing_flags_are_closed)
#[must_use]
pub const fn listing(flags: u32) -> Listing {
    match flags {
        0 | LCID_INSTALLED | LCID_SUPPORTED => Listing::Installed,
        LCID_ALTERNATE_SORTS => Listing::AlternateSorts,
        3 | 8 => Listing::Refused,
        _ => Listing::Unmeasured,
    }
}

/// 日本語の設定の地域の値の性質: 画面の言語で変わる種類は [`JAPANESE_SCREEN`] の値、他は [`TABLE`] と同じ。書く値は
/// どれも 0 で終わる。
///
/// # 契約
/// - 後: 性質が成り立たなければ panic する @test(japanese_screen_names_come_first)
#[cfg(any(test, kani))]
pub(super) fn japanese_screen_holds(kind: u32, japanese: bool) {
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
