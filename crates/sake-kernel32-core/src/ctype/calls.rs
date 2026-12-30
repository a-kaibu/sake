//! 文字の種類と大文字・小文字の写し (kernel32 の `GetStringTypeW`・`LCMapStringW`・`LCMapStringEx`)。
//!
//! 表は Windows 実機で測った UTF-16 の全ての単位 (0000..FFFF) の CT_CTYPE1・CT_CTYPE2・CT_CTYPE3 の値と、
//! LCMAP_LOWERCASE・LCMAP_UPPERCASE の写し (guest/ctype.golden から build/ctype.rs が作る)。一単位ずつ引き、
//! サロゲートも一単位として引く (実機で 256 単位ずつ問うた値と一単位ずつ問うた値が同じ)。写しは測った
//! ロケール (0・LOCALE_USER_DEFAULT・LOCALE_SYSTEM_DEFAULT・英語 0x409・日本語 0x411) で同じ。
//! MSVC6 の C 実行時ライブラリは起動で、ANSI コードページの 256 バイトを UTF-16 にして種類と写しを引く。
//! Visual C++ 2015 以後の C 実行時ライブラリは同じ写しを LCMapStringEx に地域の名前 (GetUserDefaultLocaleName) で問う。
//! 測った名前の写しは全ての単位で 0x411 と同じ (guest/lcmapex.golden の ex.*)。

pub mod ansi;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_mem::guest::{Extent, overlaps};
use sake_winapi::args::{DataLength, Flags, LocaleNumber, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::LongPtr;
use sake_winapi::step::{Answer, Halt};

pub use self::ansi::{Mapping, get_string_type_a, map_bytes};
use super::{Case, Kind, map};
use crate::cases::Kernel32Case;
use crate::codepage::CodePage;
use crate::codepage::calls::{Length, read_units};
use crate::counts::Cells;

const TRUE: u32 = 1;
/// 地域の名前の読む長さの上限。
const MAX_NAME: usize = 260;

/// 文字の種類と写しの関数の触る所。
pub trait Typing {
    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;
    /// 既定の ANSI コードページ。
    fn code_page(&self) -> CodePage;
}

/// 扱わない使い方。
fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 起こらないはずの状態。
const fn broken(message: &'static str) -> Halt {
    Halt::Broken(sake_core::end::Broken::State(message))
}

/// 書けたか。書けないメモリは偽。
const fn written(write: Result<(), Halt>) -> Result<bool, Halt> {
    match write {
        Ok(()) => Ok(true),
        Err(Halt::Fault(_)) => Ok(false),
        Err(other @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_))) => Err(other),
    }
}

/// 長さの引数の形。
///
/// # 契約
/// - 拒む: -2 より小さい長さと 0
/// - 後: -1 と -2 は終わりの 0 まで (実機で同じと測った)、正の数はその数 @test(sake::guests casemap::the_default_host_matches_windows) @test(sake::guests ctype::the_default_host_matches_windows)
fn length(value: u32) -> Result<Length, Halt> {
    match value.cast_signed() {
        -2 | -1 => Ok(Length::Terminated),
        count if count > 0 => Ok(Length::Counted(value)),
        _ => Err(refused(Kernel32Case::InputLengthBelowMinus2)),
    }
}

/// 実機で ERROR_INVALID_FLAGS と測った GetStringTypeW の種類。
const BAD_TYPES: [u32; 7] = [0, 3, 5, 6, 7, 8, 0x10];
/// LCMAP_LOWERCASE・LCMAP_UPPERCASE。
const LCMAP_LOWERCASE: u32 = 0x100;
const LCMAP_UPPERCASE: u32 = 0x200;
/// 実機で ERROR_INVALID_FLAGS と測った LCMapStringW のフラグ。
const BAD_FLAGS: [u32; 2] = [0, 0x8000_0000];
/// 写しが 0x411 と同じと測ったロケール。
const LOCALES: [u32; 5] = [0, 0x400, 0x409, 0x411, 0x800];
/// LCMapStringEx で測った地域の名前 (ASCII の大文字と小文字を区別しない。guest/lcmapex.golden の ex.EN-us)。
/// どれも写しは 0x411 と同じで、知らない形の名前 (xx-ZZ) も誤りにならない (call.bad_name)。
const LOCALE_NAMES: [&str; 7] = ["en-US", "ja-JP", "!x-sys-default-locale", "", "xx-ZZ", "ja", "en"];
/// 測った並べ方のハンドル (0 の他は 1 が ERROR_INVALID_PARAMETER)。
const BAD_SORT_HANDLE: u64 = 1;
/// 実機で ERROR_INVALID_PARAMETER と測ったロケール。
const BAD_LOCALES: [u32; 1] = [0x12345];

/// 単位の列をゲストへ書く (little endian)。書けなければ `false`。
///
/// # 契約
/// - 拒む: 書けなければ `Ok(false)`。kome の失敗はそのまま
/// - 後: `at` から `units` を書いた @test(sake::guests casemap::the_default_host_matches_windows) @test(sake::guests ctype::the_default_host_matches_windows)
fn write_units(state: &mut dyn Typing, at: u32, units: &[u16]) -> Result<bool, Halt> {
    let bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    written(state.guest().write(Va::new(at), &bytes))
}

/// 測った誤りの一つ。二つ以上なら、実機で順を測っていないので止める。
///
/// # 契約
/// - 拒む: 二つ以上の誤りなら [`Halt::Refused`]
/// - 後: 誤りが無ければ `None`、一つならその最後のエラー @test(sake::guests casemap::the_default_host_matches_windows) @test(sake::guests ctype::the_default_host_matches_windows)
fn one_error(errors: &[(bool, WinError)]) -> Result<Option<WinError>, Halt> {
    let mut first = None;
    for &(holds, error) in errors {
        if !holds {
            continue;
        }
        if first.is_some() {
            return Err(refused(Kernel32Case::UnmeasuredErrorPair));
        }
        first = Some(error);
    }
    Ok(first)
}

/// # 契約
/// - 拒む: 測っていない種類、-2 より小さい長さ、測っていない誤りの組、読めない・書けないメモリ、一部だけ重なる入れ物なら [`Halt::Refused`]
/// - 後: 列の単位ごとに実機で測った種類の値を書いて TRUE (長さ -1・-2 は終わりの 0 まで、0 の値も書く。最後のエラーは変えない)。NULL の列・NULL の出力先・長さ 0・列と同じ出力先は FALSE と ERROR_INVALID_PARAMETER、測った誤った種類 (0・3・5・6・7・8・0x10) は FALSE と ERROR_INVALID_FLAGS (何も書かない) @test(sake::guests ctype::the_default_host_matches_windows)
///
/// # Errors
/// 測っていない引数、触れられないメモリ。
pub fn get_string_type_w(state: &mut dyn Typing, (kind, text, len, types): (Number, Va, DataLength, Va)) -> Result<Answer, Halt> {
    let known = match kind.0 {
        1 => Some(Kind::Ctype1),
        2 => Some(Kind::Ctype2),
        4 => Some(Kind::Ctype3),
        _ if BAD_TYPES.contains(&kind.0) => None,
        _ => return Err(refused(Kernel32Case::UnmeasuredKind)),
    };
    let invalid = [
        (text.get() == 0, WinError::INVALID_PARAMETER),
        (types.get() == 0, WinError::INVALID_PARAMETER),
        (len.0 == 0, WinError::INVALID_PARAMETER),
        (text.get() != 0 && text == types, WinError::INVALID_PARAMETER),
        (known.is_none(), WinError::INVALID_FLAGS),
    ];
    if let Some(error) = one_error(&invalid)? {
        return Ok(Answer::fail(error, 0));
    }
    let kind = known.ok_or(broken("確かめた種類"))?;
    let units = read_units(state.guest(), text, length(len.0)?)?.ok_or(refused(Kernel32Case::UnreadableWritableMemory))?;
    let bytes = Cells { count: units.len(), width: 2 }.bytes();
    if overlaps(Extent { at: text.get(), len: bytes }, Extent { at: types.get(), len: bytes }) {
        return Err(refused(Kernel32Case::PartlyOverlappingBuffers));
    }
    let values: Vec<u16> = units.iter().map(|&unit| kind.of(unit)).collect();
    if !write_units(state, types.get(), &values)? {
        return Err(refused(Kernel32Case::UnreadableWritableMemory));
    }
    Ok(Answer::new(TRUE))
}

/// # 契約
/// - 拒む: 測っていないフラグ (LCMAP_TITLECASE などの組) とロケール、-2 より小さい長さ、大きさを問わない 0 の入れ物、測っていない誤りの組、読めない・書けないメモリ、一部だけ重なる入れ物なら [`Halt::Refused`]
/// - 後: 列 (長さ -1・-2 は終わりの 0 まで、0 も含む) の単位ごとに実機で測った写しをして、入れ物の長さ 0 なら要る数を、他は書いた数を返す (最後のエラーは変えない。列と同じ入れ物も書ける)。入れ物が足りなければ何も書かずに 0 と ERROR_INSUFFICIENT_BUFFER。NULL の列・長さ 0・負の入れ物の長さ・NULL の入れ物・測った誤ったロケール (0x12345) は 0 と ERROR_INVALID_PARAMETER、測った誤ったフラグ (0・0x80000000) は 0 と ERROR_INVALID_FLAGS @test(sake::guests casemap::the_default_host_matches_windows)
///
/// # Errors
/// 測っていない引数、触れられないメモリ。
pub fn lc_map_string_w(state: &mut dyn Typing, (locale, flags, text, len, dest, room): (LocaleNumber, Flags, Va, DataLength, Va, DataLength)) -> Result<Answer, Halt> {
    map_case(state, locale.0, flags.0, Strings { text: text.get(), len: len.0, dest: dest.get(), room: room.0 })
}

/// `GetStringTypeExW(地域, 種類, 列, 長さ, 出力先)`。
///
/// # 契約
/// - 拒む: [`LOCALES`] の外の地域と、[`get_string_type_w`] の拒むものは [`Halt::Refused`]
/// - 後: [`get_string_type_w`] と同じ @test(sake::guests x64text::the_default_host_matches_windows)
///
/// # Errors
/// 測っていない引数、触れられないメモリ。
pub fn get_string_type_ex_w(state: &mut dyn Typing, (locale, kind, text, len, types): (LocaleNumber, Number, Va, DataLength, Va)) -> Result<Answer, Halt> {
    if !LOCALES.contains(&locale.0) {
        return Err(refused(Kernel32Case::UnmeasuredLocale));
    }
    get_string_type_w(state, (kind, text, len, types))
}

/// LCMapStringW・LCMapStringEx の元と先の列。
#[derive(Clone, Copy, Debug)]
struct Strings {
    /// 元の列。
    text: u32,
    /// 元の長さ (-1・-2 は終わりの 0 まで)。
    len: u32,
    /// 先の入れ物。
    dest: u32,
    /// 先の入れ物の大きさ (単位)。
    room: u32,
}

/// LCMapStringW の手順 (LCMapStringEx は名前から引いたロケールで同じ)。
///
/// # 契約
/// - 拒む: [`lc_map_string_w`] と同じ
/// - 後: [`lc_map_string_w`] と同じ @test(sake::guests casemap::the_default_host_matches_windows) @test(sake::guests lcmapex::the_default_host_matches_windows)
fn map_case(state: &mut dyn Typing, locale: u32, flags: u32, strings: Strings) -> Result<Answer, Halt> {
    let Strings { text, len, dest, room } = strings;
    let case = match flags {
        LCMAP_LOWERCASE => Some(Case::Lower),
        LCMAP_UPPERCASE => Some(Case::Upper),
        _ if BAD_FLAGS.contains(&flags) => None,
        _ => return Err(refused(Kernel32Case::UnmeasuredFlag)),
    };
    if !LOCALES.contains(&locale) && !BAD_LOCALES.contains(&locale) {
        return Err(refused(Kernel32Case::UnmeasuredLocale));
    }
    let room = room.cast_signed();
    let invalid = [
        (text == 0, WinError::INVALID_PARAMETER),
        (len == 0, WinError::INVALID_PARAMETER),
        (room < 0, WinError::INVALID_PARAMETER),
        (dest == 0 && room > 0, WinError::INVALID_PARAMETER),
        (BAD_LOCALES.contains(&locale), WinError::INVALID_PARAMETER),
        (case.is_none(), WinError::INVALID_FLAGS),
    ];
    if let Some(error) = one_error(&invalid)? {
        return Ok(Answer::fail(error, 0));
    }
    let case = case.ok_or(broken("確かめたフラグ"))?;
    if dest != 0 && room == 0 {
        return Err(refused(Kernel32Case::NullBufferAnySize));
    }
    let units = read_units(state.guest(), Va::new(text), length(len)?)?.ok_or(refused(Kernel32Case::UnreadableWritableMemory))?;
    let mapped: Vec<u16> = units.iter().map(|&unit| map(case, unit)).collect();
    let count = u32::try_from(mapped.len()).map_err(|_| refused(Kernel32Case::SequenceOver4GiB))?;
    let Ok(room) = usize::try_from(room) else { return Err(refused(Kernel32Case::SequenceOver4GiB)) };
    if room == 0 {
        return Ok(Answer::new(count));
    }
    if room < mapped.len() {
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
    }
    let bytes = Cells { count: mapped.len(), width: 2 }.bytes();
    if dest != text && overlaps(Extent { at: text, len: bytes }, Extent { at: dest, len: bytes }) {
        return Err(refused(Kernel32Case::PartlyOverlappingBuffers));
    }
    if !write_units(state, dest, &mapped)? {
        return Err(refused(Kernel32Case::UnreadableWritableMemory));
    }
    Ok(Answer::new(count))
}

/// 地域の名前 `name` を測ったか (ASCII の大文字と小文字を区別しない)。
///
/// # 契約
/// - 後: [`LOCALE_NAMES`] のどれかと ASCII の大文字と小文字を除いて同じなら真 @test(sake::guests lcmapex::the_default_host_matches_windows) @kani(lcmapex_measured_names)
fn measured_locale_name(name: &[u8]) -> bool {
    LOCALE_NAMES.iter().any(|known| known.as_bytes().eq_ignore_ascii_case(name))
}

/// `LCMapStringEx(名前, 旗, 元, 元の長さ, 先, 先の大きさ, 版の情報, 予約, 並べ方のハンドル)`。
///
/// # 契約
/// - 拒む: 測っていない地域の名前、大きさの欄が 0 でない版の情報、1 でない並べ方のハンドルと、[`lc_map_string_w`] の拒むものは [`Halt::Refused`]
/// - 後: NULL (利用者の既定) と測った名前は [`lc_map_string_w`] の 0x411 と同じ写しと誤り。予約は見ない。大きさの欄が 0 の版の情報は何も書かずに 0 と ERROR_INSUFFICIENT_BUFFER、並べ方のハンドル 1 は 0 と ERROR_INVALID_PARAMETER @test(sake::guests lcmapex::the_default_host_matches_windows)
///
/// # Errors
/// 測っていない引数、触れられないメモリ。
pub fn lc_map_string_ex(state: &mut dyn Typing, (name, flags, text, len, dest, room, version, _reserved, sort): (Va, Flags, Va, DataLength, Va, DataLength, Va, Va, LongPtr)) -> Result<Answer, Halt> {
    if name.get() != 0 {
        let named = state.guest().wide_string(name, MAX_NAME.saturating_add(1))?.ok_or(refused(Kernel32Case::NameOver260Chars))?;
        let named: Vec<u8> = named.iter().map(|&unit| u8::try_from(unit).ok().filter(u8::is_ascii)).collect::<Option<_>>().ok_or(refused(Kernel32Case::NonAsciiName))?;
        if !measured_locale_name(&named) {
            return Err(refused(Kernel32Case::UnmeasuredLocaleName));
        }
    }
    if version.get() != 0 {
        let size = u32::from_le_bytes(state.guest().read::<4>(version)?);
        if size != 0 {
            return Err(refused(Kernel32Case::UnmeasuredVersionInfo));
        }
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
    }
    match sort.0 {
        0 => {}
        BAD_SORT_HANDLE => return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)),
        _ => return Err(refused(Kernel32Case::UnmeasuredSortHandle)),
    }
    map_case(state, 0x411, flags.0, Strings { text: text.get(), len: len.0, dest: dest.get(), room: room.0 })
}
