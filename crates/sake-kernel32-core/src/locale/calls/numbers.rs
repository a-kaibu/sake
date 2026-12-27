//! 地域の番号と名前の対応 (`LCIDToLocaleName`・`LocaleNameToLCID`・`ConvertDefaultLocale`・`GetSystemDefaultLocaleName`)。
//!
//! Windows 実機 (guest/localeids.golden・guest/localetab.golden) で測った:
//! - 番号と名前の表は、国の無い地域と並べ方の違う地域を含む。国の無い地域は、LOCALE_ALLOW_NEUTRAL_NAMES が無ければ既定の国の地域になる。
//! - 既定の地域を指す番号 ([`is_default`])・NULL の名前・`!x-sys-default-locale` は、設定の既定の地域。
//! - 名前は大文字と小文字を区別せず、表の名前では `_` は `-` と同じ。表に無い名前は、形が正しければ LOCALE_CUSTOM_UNSPECIFIED (0x1000)、正しくなければ誤り。
//! - 表に無い名前の `_` は、決まった所にしか置けない ([`joined`])。ただし正しいと一度答えた名前は覚えられ、その後は `-` を `_` にした名前も正しい (guest/localecache.golden)。
//! - 足りない入れ物には、入る所までの名前と終わりの 0 を書いて ERROR_INSUFFICIENT_BUFFER。GetSystemDefaultLocaleName は 5 単位より小さい入れ物には書かない。

use sake_winapi::args::{DataLength, Flags, LocaleNumber};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::named::default_locale_name;
use super::threads::locale_of;
use super::{Localed, le_units, refused};
use crate::cases::Kernel32Case;
use crate::locale::{UNNUMBERED, id_of, is_default, numbered, same_name};

/// 名前の引数の長さの上限 (単位)。
const MAX_TEXT: usize = 0x7FFF;
/// LOCALE_ALLOW_NEUTRAL_NAMES。
const ALLOW_NEUTRAL: u32 = 0x0800_0000;
/// LOCALE_CUSTOM_DEFAULT。
const CUSTOM_DEFAULT: u32 = 0xC00;
/// 既定の地域を指す名前 (LOCALE_NAME_SYSTEM_DEFAULT)。
const SYSTEM_DEFAULT_NAME: &str = "!x-sys-default-locale";
/// GetSystemDefaultLocaleName が書き始める入れ物の大きさ。
const DEFAULT_ROOM: u32 = 5;

/// `LocaleNameToLCID(名前, 旗)`。
///
/// # 契約
/// - 拒む: 長すぎる名前は `Unsupported`。読めなければアクセス違反の返事
/// - 後: NULL と `!x-sys-default-locale` は既定の地域の番号、他は [`id_of`] の番号で、最後のエラーは変えない。LOCALE_ALLOW_NEUTRAL_NAMES の他の旗と、形の正しくない名前は 0 と ERROR_INVALID_PARAMETER @test(sake::guests localeids::the_default_host_matches_windows)
pub fn locale_name_to_lcid(mut state: Localed<'_>, (name, flags): (Va, Flags)) -> Result<Answer, Halt> {
    if flags.0 & !ALLOW_NEUTRAL != 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let name = if name.get() == 0 { None } else { Some(state.guest.wide_string(name, MAX_TEXT)?.ok_or(refused(Kernel32Case::TextTooLong))?) };
    let found = match name.as_deref() {
        Some(name) if !same_name(name, SYSTEM_DEFAULT_NAME) => id_of(state.accepted, name, flags.0 != 0),
        Some(_) | None => Some(locale_of(state.code_page)),
    };
    Ok(match found {
        Some(id) => Answer::new(id),
        None => Answer::fail(WinError::INVALID_PARAMETER, 0),
    })
}

/// `LCIDToLocaleName(番号, 名前, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 書けなければアクセス違反の返事
/// - 後: 大きさ 0 なら要る単位の数、収まれば名前と終わりの 0 を書いてその数を返し、最後のエラーは変えない。収まらなければ入る所まで書いて 0 と ERROR_INSUFFICIENT_BUFFER。LOCALE_ALLOW_NEUTRAL_NAMES の他の旗・表に無い番号・負の大きさ・大きさのある NULL の入れ物は 0 と ERROR_INVALID_PARAMETER @test(sake::guests localeids::the_default_host_matches_windows) @test(sake::guests localetab::the_default_host_matches_windows)
pub fn lcid_to_locale_name(state: Localed<'_>, (id, out, size, flags): (LocaleNumber, Va, DataLength, Flags)) -> Result<Answer, Halt> {
    let name = if is_default(id.0) {
        Some(default_locale_name(state.code_page))
    } else {
        numbered(id.0).map(|known| if flags.0 == 0 { known.specific_name } else { known.name })
    };
    match name {
        Some(name) if flags.0 & !ALLOW_NEUTRAL == 0 && size.0.cast_signed() >= 0 && (out.get() != 0 || size.0 == 0) => {
            if size.0 == 0 {
                return needed(name).map(Answer::new);
            }
            write_name(state.guest, name, out, size.0)
        }
        Some(_) | None => Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)),
    }
}

/// 名前 `name` と終わりの 0 の単位の数。
///
/// # 契約
/// - 拒む: 32 ビットを超える長さは扱わない
/// - 後: 名前の長さに 1 を足した数 @test(sake::guests localeids::the_default_host_matches_windows)
fn needed(name: &str) -> Result<u32, Halt> {
    u32::try_from(name.len().saturating_add(1)).map_err(|_| refused(Kernel32Case::TextTooLong))
}

/// ASCII の名前 `name` を、0 でない `size` 単位の入れ物 `out` に書く。
///
/// # 契約
/// - 拒む: 書けなければアクセス違反の返事
/// - 後: 収まれば名前と終わりの 0 を書いてその数、収まらなければ `size` - 1 単位と終わりの 0 を書いて 0 と ERROR_INSUFFICIENT_BUFFER @test(sake::guests localeids::the_default_host_matches_windows)
fn write_name(mut guest: Guest<'_>, name: &str, out: Va, size: u32) -> Result<Answer, Halt> {
    let count = needed(name)?;
    let mut units: Vec<u16> = name.encode_utf16().collect();
    units.truncate(sake_num::host_len(size.saturating_sub(1)));
    units.push(0);
    guest.write(out, &le_units(&units))?;
    Ok(if count > size { Answer::fail(WinError::INSUFFICIENT_BUFFER, 0) } else { Answer::new(count) })
}

/// `ConvertDefaultLocale(番号)`。
///
/// # 契約
/// - 後: 既定の地域を指す番号は既定の地域の番号、国の無い地域は国のある地域の番号 (番号が無ければ LOCALE_CUSTOM_DEFAULT)、他はそのままの番号。最後のエラーは変えない @test(sake::guests localeids::the_default_host_matches_windows)
pub fn convert_default_locale(state: Localed<'_>, (id,): (LocaleNumber,)) -> Result<Answer, Halt> {
    if is_default(id.0) {
        return Ok(Answer::new(locale_of(state.code_page)));
    }
    Ok(Answer::new(match numbered(id.0) {
        // 国のある地域に番号が無ければ LOCALE_CUSTOM_DEFAULT。
        Some(known) if known.specific_id == UNNUMBERED => CUSTOM_DEFAULT,
        Some(known) => known.specific_id,
        None => id.0,
    }))
}

/// `GetSystemDefaultLocaleName(名前, 大きさ)`。
///
/// # 契約
/// - 拒む: 書けなければ (NULL を含む) アクセス違反の返事
/// - 後: 収まれば既定の地域の名前と終わりの 0 を書いてその数を返し、最後のエラーは変えない。負の大きさは 0 と ERROR_INVALID_PARAMETER、5 単位より小さければ書かずに、収まらなければ入る所まで書いて 0 と ERROR_INSUFFICIENT_BUFFER @test(sake::guests localeids::the_default_host_matches_windows) @test(sake::guests rawptrk::the_default_host_matches_windows)
pub fn get_system_default_locale_name(state: Localed<'_>, (out, size): (Va, DataLength)) -> Result<Answer, Halt> {
    if size.0.cast_signed() < 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    if size.0 < DEFAULT_ROOM {
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
    }
    write_name(state.guest, default_locale_name(state.code_page), out, size.0)
}

