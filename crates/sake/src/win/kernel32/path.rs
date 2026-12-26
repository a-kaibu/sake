//! Win32 のファイル名から、記憶域の根からの道筋を作る。
//!
//! 扱うのは、現在のディレクトリからの相対名と `C:\` からの絶対名である。名前のバイトは既定の ANSI
//! コードページで読む: 932 では Shift_JIS の文字にし (2 バイト目の 0x5C は区切りでない)、1252 では
//! ASCII だけを扱う。932 の読み方は日本語版 Windows 実機の出力 (guest/sjispath.ja-golden) に合わせる:
//! 変換できない組は MultiByteToWideChar のフラグ無しと同じ U+30FB に置き換え、名前の終わりの先頭の
//! バイトだけの文字は捨てる。
//! ドライブは `C:` だけで、`C:\` が記憶域の根に対応する。相対名と `C:名前` (現在のディレクトリは常に C: に
//! あるので、ドライブごとの現在のディレクトリは現在のディレクトリ) は現在のディレクトリ (SetCurrentDirectoryA で
//! 移る。始めは `C:\`) から読む (guest/curdir.golden)。それ以外の形は、エラーコードが
//! 決まっているものはそれを、決めていないものは対応範囲の外であることを返す。

#[cfg(kani)]
mod proofs;

pub use sake_kernel32_core::files::name::{BACKSLASH, SLASH, separator};
use sake_num::{Absent, OrAbsent as _};
use crate::win::cases::Kernel32Case;
use crate::host::{HostPath, fold_code_point};
use crate::text::{CodePoint, Wide, Wtf8};
use crate::run::CodePage;
use crate::win::kernel32::codepage::cp932::{Encoded, Invalid, decode_one, encode, is_lead};
use crate::win::kernel32::codepage::{oem437_unit, western, western_fit, western_unit};
use crate::win::kernel32::names::{Letters, NamePage};
use crate::win::error::WinError;

/// 名前から道筋を作れなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathError {
    /// ゲストへ返すエラー。
    Guest(WinError),
    /// 対応範囲に無い形。
    Unsupported(Kernel32Case),
}

/// 名前として使えない文字。
const fn forbidden(unit: u16) -> bool {
    matches!(unit, 0..=0x1F | LESS | GREATER | QUOTE | BAR | QUESTION | STAR)
}

/// コロンの文字。
pub const COLON: u16 = 0x3A;
/// 点の文字。
pub const DOT: u16 = 0x2E;
/// 空白の文字。
pub const SPACE: u16 = 0x20;
const LESS: u16 = 0x3C;
const GREATER: u16 = 0x3E;
const QUOTE: u16 = 0x22;
const BAR: u16 = 0x7C;
/// 疑問符の文字。
pub const QUESTION: u16 = 0x3F;
const STAR: u16 = 0x2A;

/// ASCII の文字の単位の並び。
///
/// # 契約
/// - 後: 各々のバイトを単位にした並び @test(names_fold_dots_like_the_model)
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
fn ascii_units(text: &[u8]) -> Vec<u16> {
    text.iter().map(|byte| u16::from(*byte)).collect()
}

/// 単位の並び `units` が ASCII の `text` と、ASCII の大文字と小文字を区別せずに同じか。
///
/// # 契約
/// - 後: 長さが同じで、各々の単位が ASCII の大文字と小文字を区別せずに `text` のバイトと同じなら真 @test(names_fold_dots_like_the_model)
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
#[must_use]
pub fn ascii_eq(units: &[u16], text: &[u8]) -> bool {
    units.len() == text.len() && units.iter().zip(text).all(|(unit, byte)| u8::try_from(*unit).is_ok_and(|unit| unit.eq_ignore_ascii_case(byte)))
}

/// 名前のバイトを、受け取る名前のコードページ `page` の文字にする。
///
/// # 契約
/// - 拒む: 932 の置き換える変換が失敗するか、表の文字がサロゲートなら `Unsupported` (1252 は拒まない)
/// - 後: 932 は MultiByteToWideChar(932, 0) と同じ UTF-16 の単位の列 (変換できない組は U+30FB) から、終わりの先頭のバイトだけの文字を除いたもの。1252 と 437 は MultiByteToWideChar(コードページ, 0) と同じ表の文字 @test(sake::guests oemnames::the_default_host_matches_windows) @test(shift_jis_names_decode_like_windows) @test(western_names_follow_the_1252_table)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub(super) fn decode(name: &[u8], page: NamePage) -> Result<Vec<u16>, PathError> {
    match page.letters() {
        Letters::Western => Ok(name.iter().map(|byte| western_unit(*byte)).collect()),
        Letters::Oem437 => Ok(name.iter().map(|byte| oem437_unit(*byte)).collect()),
        Letters::Japanese => {
            let mut text = Vec::with_capacity(name.len());
            let mut rest = name;
            while let Some((first, tail)) = rest.split_first() {
                // 終わりの先頭のバイトだけの文字は、Windows のファイルの関数が捨てる (MultiByteToWideChar は
                // U+30FB にする)。
                if tail.is_empty() && is_lead(*first) {
                    break;
                }
                let (unit, next) = decode_one(*first, tail, Invalid::Replace).map_err(|_| PathError::Unsupported(Kernel32Case::NameUnreadableIn932))?;
                // 932 の表の文字は全て基本多言語面のサロゲートでない文字である。
                if crate::text::is_surrogate(u32::from(unit)) {
                    return Err(PathError::Unsupported(Kernel32Case::SurrogateIn932Table));
                }
                text.push(unit);
                rest = next;
            }
            Ok(text)
        }
    }
}

/// 拡張子を除いた名前が、DOS のデバイスの名前か。
///
/// # 契約
/// - 後: 拡張子と後ろの空白を除いた名前 (UTF-16 の単位の並び) が DOS のデバイスの名前 (CON、PRN、AUX、NUL、CONIN$、CONOUT$、COM1-9、LPT1-9。大文字小文字を区別しない) か @test(names_fold_dots_like_the_model)
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
pub(super) fn is_device(part: &[u16]) -> bool {
    let mut stem = part.split(|unit| *unit == DOT).next().absent(Absent::Empty, part);
    while let Some((&SPACE, rest)) = stem.split_last() {
        stem = rest;
    }
    const FIXED: [&[u8]; 6] = [b"CON", b"PRN", b"AUX", b"NUL", b"CONIN$", b"CONOUT$"];
    if FIXED.iter().any(|name| ascii_eq(stem, name)) {
        return true;
    }
    let (head, digit) = stem.split_at_checked(3).absent(Absent::PastEnd, (stem, &[]));
    (ascii_eq(head, b"COM") || ascii_eq(head, b"LPT")) && matches!(digit, [0x31..=0x39])
}

/// ANSI 版の関数が受け取る名前の長さの上限 (終わりの 0 を含めない)。
pub const MAX_PATH_CHARS: usize = 259;

/// Windows 実機で無いと測ったデバイスの名前 (SoftICE などのデバッガと監視の道具のドライバー、guest/devopen.golden・
/// guest/devshare.golden)。ASCII の大文字で書く。
const ABSENT_DEVICES: [&[u8]; 12] = [b"SICE", b"NTICE", b"SIWVID", b"SIWDEBUG", b"ICEEXT", b"DBXSTAND", b"EXSTAND", b"TRW", b"FILEVXD", b"FILEMON", b"REGVXD", b"REGMON"];

/// 名前 `name` がデバイスの名前空間 (`\\.\`、区切りは `\` か `/`) の、Windows 実機で無いと測ったデバイスか。
///
/// # 契約
/// - 後: 区切り二つと `.` と区切りの後が [`ABSENT_DEVICES`] のどれか (ASCII の大文字と小文字を区別しない) なら真 @test(sake::guests devopen::the_default_host_matches_windows) @test(sake::guests devshare::the_default_host_matches_windows) @kani(absent_device_names)
///
/// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
#[must_use]
pub fn absent_device(name: &[u8]) -> bool {
    // 残りの切れ端の型紙 (`[first, second, b'.', third, rest @ ..]`) は Flux が扱えないので、位置で読む。
    let separator = |byte: u8| byte == b'\\' || byte == b'/';
    let (Some(&first), Some(&second), Some(&dot), Some(&third), Some(rest)) = (name.first(), name.get(1), name.get(2), name.get(3), name.get(4..)) else { return false };
    separator(first) && separator(second) && dot == b'.' && separator(third) && ABSENT_DEVICES.iter().any(|device| device.eq_ignore_ascii_case(rest))
}

/// 名前の終わり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// 名前の部分か、根の区切りで終わる (`C:\`)、または終わり方を問わない名前。
    Name,
    /// 名前の部分の後の区切り (`\`・`/`) で終わる。
    Separator,
}

/// 名前の UTF-16 の単位の並び `units` の終わり方。
///
/// # 契約
/// - 後: 終わりの単位が `\` か `/` なら `Separator`、他は `Name` @test(sake::guests fileattr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (終わりを見るだけ)
#[must_use]
pub const fn ending_of(units: &[u16]) -> Ending {
    match units.last() {
        Some(&(0x5C | 0x2F)) => Ending::Separator,
        Some(_) | None => Ending::Name,
    }
}

/// Win32 のファイル名を解釈する。
///
/// # 契約
/// - 拒む: 文字にして空の名前は PATH_NOT_FOUND、使えない文字は INVALID_NAME (ゲストへ返す)。MAX_PATH を超える、`decode` の扱わない、UNC、C: 以外のドライブ、ストリーム、点か空白で終わる、DOS のデバイスの名前は扱わない
/// - 後: `page` で文字にし、区切りか `C:\` で始まれば根から、他 (`C:名前` を含む) は現在のディレクトリ `current` から、`.` と空の部分を除き `..` で一つ戻した (根より上へは戻らない)、C: の根からの部分の並び @test(names_fold_dots_like_the_model)
/// - 失敗: 何も変えない @test(any_name_is_plain_parts_or_refused)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub fn resolve(name: &[u8], page: NamePage, current: &HostPath) -> Result<HostPath, PathError> {
    resolve_ending(name, page, current).map(|(path, _)| path)
}

/// Win32 のファイル名を解釈し、文字にした名前の終わり方も答える (区切りの 0x5C を後ろのバイトに持つ 932 の文字を区切りと見ない)。
///
/// # 契約
/// - 拒む: `resolve` と同じ
/// - 後: `resolve` の道筋と、文字にした名前の終わり方 ([`ending_of`]) @test(sake::guests fileattr::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(any_name_is_plain_parts_or_refused)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub fn resolve_ending(name: &[u8], page: NamePage, current: &HostPath) -> Result<(HostPath, Ending), PathError> {
    if name.len() > MAX_PATH_CHARS {
        return Err(PathError::Unsupported(Kernel32Case::NameOverMaxPath));
    }
    let decoded = decode(name, page)?;
    if decoded.is_empty() {
        return Err(PathError::Guest(WinError::PATH_NOT_FOUND));
    }
    Ok((resolve_units(&decoded, current)?, ending_of(&decoded)))
}

/// UTF-16 の名前 `text` (W 版の関数) を、現在のディレクトリ `current` から解釈する。名前は単位の並びのまま
/// 読み、対になっていないサロゲートもそのまま名前の一部にする (guest/lonename.golden)。
///
/// # 契約
/// - 拒む: 空の名前は PATH_NOT_FOUND。他は `resolve` と同じ
/// - 後: `resolve` と同じ部分の並び (A 版の関数は名前を UTF-16 にしてから W 版と同じに読む) @test(sake::guests widefiles::the_default_host_matches_windows) @test(sake::guests lonename::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(sake::guests widefiles::the_default_host_matches_windows)
pub fn resolve_wide(text: &Wide, current: &HostPath) -> Result<HostPath, PathError> {
    if text.is_empty() {
        return Err(PathError::Guest(WinError::PATH_NOT_FOUND));
    }
    resolve_units(text.units(), current)
}

/// 名前の部分の長さの上限 (NTFS の 255 単位)。
const MAX_PART_UNITS: usize = 255;

/// 区切りで終わる検索の名前の、答えを測った最後の部分の長さの上限 (255 単位の部分の後の区切りは別のエラーになる)。
const MEASURED_PART_UNITS: usize = 247;

/// ドライブを除いた名前 `rest` に現在のディレクトリ `current` をつないだ、畳む前の長さが MAX_PATH に収まるか。
///
/// # 契約
/// - 後: 区切りで始まれば `C:` の後、他は現在のディレクトリと区切りの後につないだ長さが 259 単位以下か (`.` と `..` も数える、guest/attrlong.golden) @test(sake::path path::names_over_max_path_are_counted_before_folding) @test(sake::guests attrlong::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (長さを足すだけ)
fn within_max_path(rest: &[u16], current: &HostPath) -> bool {
    let place = current.parts().iter().fold(0usize, |length, part| length.saturating_add(1).saturating_add(part.to_units().len()));
    joined_fits(rest.len(), rest.first().copied().is_some_and(separator), place)
}

/// ドライブを除いた長さ `rest` の名前 (`rooted` なら区切りで始まる) を、ドライブを除いた長さ `place` の現在のディレクトリにつないで MAX_PATH に収まるか。
///
/// # 契約
/// - 後: `C:` と、区切りで始まらなければ現在のディレクトリと区切りを足した長さが 259 単位以下 @kani(path_joined_fits) @test(sake::path path::names_over_max_path_are_counted_before_folding)
///
/// 篩型で絞らない: 長さはどの値でも (足すだけで、溢れれば収まらない)
const fn joined_fits(rest: usize, rooted: bool, place: usize) -> bool {
    let before = if rooted { 2 } else { place.saturating_add(3) };
    rest.saturating_add(before) <= MAX_PATH_CHARS
}

/// `\\?\X:\` で始まる名前 (正規化を省かせる名前) が、正規化しても変わらない形なら、接頭辞を除いた `X:\…`。
///
/// # 契約
/// - 拒む: 他の名前は `None`: UNC とデバイス、`/`、空か `.`・`..` の部分、点か空白で終わる部分、DOS のデバイスの名前を含むもの (どれも正規化を省くと違う名前になる)。末尾の区切り一つは除かない
/// - 後: 返す切れ端は、そのまま解釈しても同じ部分の並びになる @test(sake::path path::a_verbatim_name_is_the_plain_name) @test(sake::guests verbatim::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み分けるだけ)
fn plain_verbatim(text: &[u16]) -> Option<&[u16]> {
    let rest = text.strip_prefix(&[BACKSLASH, BACKSLASH, QUESTION, BACKSLASH])?;
    let (&[drive, colon, root], tail) = rest.split_first_chunk()?;
    let lettered = u8::try_from(drive).is_ok_and(|drive| drive.is_ascii_alphabetic());
    if !lettered || colon != COLON || root != BACKSLASH || tail.contains(&SLASH) {
        return None;
    }
    let tail = tail.strip_suffix(&[BACKSLASH]).absent(Absent::NotFound, tail);
    (tail.is_empty() || kept_by_folding(tail)).then_some(rest)
}

/// 区切り (`\`) で分けた全ての部分が、正規化で変わらないか。
///
/// # 契約
/// - 後: 空の部分、点か空白で終わる部分 (`.`・`..` を含む)、DOS のデバイスの名前が無ければ真 @test(sake::path path::a_verbatim_name_is_the_plain_name)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み分けるだけ)
fn kept_by_folding(tail: &[u16]) -> bool {
    for part in tail.split(|unit| *unit == BACKSLASH) {
        if part.is_empty() || matches!(part.last(), Some(&(DOT | SPACE))) || is_device(part) {
            return false;
        }
    }
    true
}

/// 空でない名前 (UTF-16 の単位の並び) `text` を、現在のディレクトリ `current` から解釈する。区切りと意味を持つ
/// 文字は ASCII なので、単位の並びのまま分ける (サロゲートの対を分けない)。
///
/// # 契約
/// - 拒む: `resolve` と同じ (使えない文字と 255 単位を超える部分は INVALID_NAME、[`within_max_path`] でない名前、UNC、C: 以外のドライブ、ストリーム、点か空白で終わる、DOS のデバイスの名前は扱わない)
/// - 後: `resolve` と同じ部分の並び @test(names_fold_dots_like_the_model)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み分けるだけ)
fn resolve_units(text: &[u16], current: &HostPath) -> Result<HostPath, PathError> {
    let text = plain_verbatim(text).absent(Absent::Declined, text);
    if text.first().copied().is_some_and(separator) && text.get(1).copied().is_some_and(separator) {
        return Err(PathError::Unsupported(Kernel32Case::UncOrDeviceNamespace));
    }
    // 残りの切れ端の型紙 (`[drive, COLON, tail @ ..]`) は Flux が扱えないので、位置で読む。
    let rest = match (text.first().and_then(|unit| u8::try_from(*unit).ok()), text.get(1)) {
        (Some(drive), Some(&COLON)) if drive.is_ascii_alphabetic() => {
            if !drive.eq_ignore_ascii_case(&b'C') {
                return Err(PathError::Unsupported(Kernel32Case::DriveOtherThanC));
            }
            text.get(2..).absent_default(Absent::PastEnd)
        }
        _ => text,
    };
    if !within_max_path(rest, current) {
        return Err(PathError::Unsupported(Kernel32Case::NameOverMaxPath));
    }
    let mut parts: Vec<Wtf8> = if rest.first().copied().is_some_and(separator) { Vec::new() } else { current.parts().to_vec() };
    // 終わりの部分の点と空白は、名前に入らない (guest/fullname.golden・guest/d3dfiles.golden)。
    let last = rest.iter().rposition(|unit| separator(*unit)).map(|at| at.saturating_add(1)).absent(Absent::NotFound, 0);
    let kept = rest.iter().rposition(|unit| !matches!(*unit, DOT | SPACE)).map(|at| at.saturating_add(1)).absent(Absent::NotFound, 0);
    let rest = if kept > last { rest.get(..kept).absent(Absent::PastEnd, rest) } else { rest };
    for part in rest.split(|unit| separator(*unit)) {
        match part {
            [] | [DOT] => {}
            [DOT, DOT] => {
                parts.pop();
            }
            _ => {
                if part.len() > MAX_PART_UNITS || part.iter().any(|unit| forbidden(*unit)) {
                    return Err(PathError::Guest(WinError::INVALID_NAME));
                }
                if matches!(part.last(), Some(&(DOT | SPACE))) {
                    return Err(PathError::Unsupported(Kernel32Case::NameEndsWithDotOrSpace));
                }
                if is_device(part) {
                    return Err(PathError::Unsupported(Kernel32Case::DosDeviceName));
                }
                parts.push(Wtf8::from_units(part));
            }
        }
    }
    // コロンは最後の部分でだけストリームの区切りで、途中の部分では使えない文字 (guest/d3dfiles.golden)。
    if let Some((last, folders)) = parts.split_last() {
        let coloned = |part: &Wtf8| part.to_units().contains(&COLON);
        if folders.iter().any(coloned) || coloned(last) && text.last().copied().is_some_and(separator) {
            return Err(PathError::Guest(WinError::INVALID_NAME));
        }
        // ストリームの前のファイルの名前が空の名前 (SQLite の ":memory:") は、名前の形が正しくない (guest/x64text.golden の colon)。
        if last.to_units().first() == Some(&COLON) {
            return Err(PathError::Guest(WinError::INVALID_NAME));
        }
        if coloned(last) {
            return Err(PathError::Unsupported(Kernel32Case::ColonInName));
        }
    }
    Ok(HostPath::new(parts))
}

/// UTF-16 の単位の並び `text` を既定の ANSI コードページ `code_page` のバイトにする。
///
/// # 契約
/// - 拒む: そのコードページに無い文字 (サロゲートを含む) は扱わない (最も近い文字への置き換えは測っていない)
/// - 後: 932 は WideCharToMultiByte(932, WC_NO_BEST_FIT_CHARS) と同じバイト、1252 は表のそのままの対応 @test(shift_jis_names_decode_like_windows) @test(western_names_follow_the_1252_table)
///
/// 篩型で絞らない: 単位はどの値でも (読み書きするか返すだけ)
pub fn encode_units(text: &[u16], code_page: CodePage) -> Result<Vec<u8>, PathError> {
    let mut out = Vec::with_capacity(text.len());
    for &unit in text {
        match code_page {
            CodePage::Western => out.push(western(unit).ok_or(PathError::Unsupported(Kernel32Case::CharNotIn1252))?),
            CodePage::Japanese => {
                if crate::text::is_surrogate(u32::from(unit)) {
                    return Err(PathError::Unsupported(Kernel32Case::CharOutsideBmp));
                }
                match encode(unit, false) {
                    Encoded::One(byte) => out.push(byte),
                    Encoded::Two(lead, trail) => out.extend([lead, trail]),
                    Encoded::Default => return Err(PathError::Unsupported(Kernel32Case::CharNotIn932)),
                }
            }
        }
    }
    Ok(out)
}

/// 返す名前の UTF-16 の単位の並び `text` を、既定の ANSI コードページ `code_page` のバイトにする。
///
/// # 契約
/// - 拒む: 932 は [`encode_units`] と同じ
/// - 後: 932 は [`encode_units`] と同じ、1252 は表に無い文字も似た文字か `?` にする (WideCharToMultiByte の既定の変換と同じ、guest/oemnames.golden の name) @test(sake::guests oemnames::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位はどの値でも (表を引くだけ)
pub(super) fn answer_units(text: &[u16], code_page: CodePage) -> Result<Vec<u8>, PathError> {
    match code_page {
        CodePage::Western => Ok(text.iter().map(|unit| western_fit(*unit)).collect()),
        CodePage::Japanese => encode_units(text, code_page),
    }
}

/// 名前 `name` (WTF-8) を既定の ANSI コードページ `code_page` のバイトにする。
///
/// # 契約
/// - 拒む: [`answer_units`] と同じ
/// - 後: 名前の UTF-16 の単位の並びを [`answer_units`] にしたバイト @test(western_names_follow_the_1252_table)
///
/// 篩型で絞らない: 名前はどの長さでも (コードページの表で引くだけ)
pub fn encode_name(name: &Wtf8, code_page: CodePage) -> Result<Vec<u8>, PathError> {
    answer_units(&name.to_units(), code_page)
}

/// 単位 `units` と終わりの 0 の、ゲストへ書くバイト。
///
/// # 契約
/// - 後: 各単位の下位・上位のバイトの後に 0 が二つ @test(sake::guests fullpathw::the_default_host_matches_windows) @test(sake::guests wideenv::the_default_host_matches_windows) @test(sake::guests volinfo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[must_use]
pub fn terminated(units: &[u16]) -> Vec<u8> {
    units.iter().chain(&[0]).flat_map(|unit| unit.to_le_bytes()).collect()
}

/// 現在のディレクトリ `current` の名前の UTF-16 の単位。
///
/// # 契約
/// - 後: 根は `C:\`、他は `C:\` に部分を `\` で繋いだ単位 (終わりに区切りを付けない、guest/curdir.golden) @test(sake::guests curdir::the_default_host_matches_windows) @test(sake::guests volinfo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 道筋はどの長さでも (繋ぐだけ)
#[must_use]
pub fn current_units(current: &HostPath) -> Vec<u16> {
    let mut text = ascii_units(b"C:\\");
    for (at, part) in current.parts().iter().enumerate() {
        if at > 0 {
            text.push(BACKSLASH);
        }
        text.extend(part.to_units());
    }
    text
}

/// 現在のディレクトリ `current` の名前 (`GetCurrentDirectoryA` の答え)。
///
/// # 契約
/// - 拒む: [`answer_units`] と同じ
/// - 後: [`current_units`] のバイト @test(sake::guests curdir::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
pub fn current_name(current: &HostPath, code_page: CodePage) -> Result<Vec<u8>, PathError> {
    answer_units(&current_units(current), code_page)
}

/// FindFirstFileA の名前を分けた結果: 探すディレクトリと、最後の部分の型紙。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Search {
    /// 探すディレクトリ。
    pub dir: HostPath,
    /// 最後の部分 (`*` と `?` を含みうる)。
    pub pattern: Wtf8,
}

/// FindFirstFileA の名前 `name` を、探すディレクトリと型紙に分ける。
///
/// # 契約
/// - 拒む: MAX_PATH を超える名前は扱わない。他は [`search_units`] と同じ
/// - 後: `page` で文字にして [`search_units`] で分けた結果 @test(search_names_split_like_windows)
/// - 失敗: 何も変えない @test(search_names_split_like_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub fn search(name: &[u8], page: NamePage, current: &HostPath) -> Result<Search, PathError> {
    if name.len() > MAX_PATH_CHARS {
        return Err(PathError::Unsupported(Kernel32Case::NameOverMaxPath));
    }
    search_units(&decode(name, page)?, current)
}

/// FindFirstFileW の名前 (UTF-16 の単位の並び) `text` を、探すディレクトリと型紙に分ける。
///
/// # 契約
/// - 拒む: 空の名前は PATH_NOT_FOUND、現在のディレクトリとつないで MAX_PATH を超える名前は PATH_NOT_FOUND、区切りで終わる名前と 255 単位を超える型紙は INVALID_PARAMETER (ゲストへ返す、guest/attrlong.golden と guest/findfile.golden と guest/findfilew.golden の empty_pattern・trailing)。ディレクトリの部分は `resolve` と同じ。247 単位を超える部分の後の区切り、型紙の `*`・`?` 以外の使えない文字、コロン、`.`・`..` の他の点か空白で終わる型紙、区切りの無い `C:` の名前は扱わない。`.`・`..` で終わる名前は [`search_dots`]
/// - 後: 最後の区切りまでを `resolve` で解釈したディレクトリ (区切りが無ければ現在のディレクトリ) と、その後ろの型紙 @test(search_names_split_like_windows) @test(sake::guests findfilew::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(search_names_split_like_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub fn search_units(text: &[u16], current: &HostPath) -> Result<Search, PathError> {
    if text.is_empty() {
        return Err(PathError::Guest(WinError::PATH_NOT_FOUND));
    }
    let rest = if text.get(1) == Some(&COLON) { text.get(2..).absent_default(Absent::PastEnd) } else { text };
    if !within_max_path(rest, current) {
        return Err(PathError::Guest(WinError::PATH_NOT_FOUND));
    }
    // 最後の部分が `.` か `..` の名前は、完全な名前にしてから、その親のディレクトリで最後の名前を探す。
    if let Some(search) = search_dots(text, current) {
        return search;
    }
    // 最後の区切りの後ろが型紙、前がディレクトリ (区切りが無ければ全てが型紙)。
    let mut split = text.rsplitn(2, |unit| separator(*unit));
    let pattern = split.next().absent_default(Absent::Empty);
    let dir = match split.next() {
        Some(head) => {
            let mut dir = head.to_vec();
            dir.push(BACKSLASH);
            resolve_units(&dir, current)?
        }
        None if text.get(1) == Some(&COLON) => return Err(PathError::Unsupported(Kernel32Case::DriveWithoutSeparator)),
        None => current.clone(),
    };
    if pattern.is_empty() && dir.parts().last().is_some_and(|part| part.to_units().len() > MEASURED_PART_UNITS) {
        return Err(PathError::Unsupported(Kernel32Case::NameOverMaxPath));
    }
    if pattern.is_empty() || pattern.len() > MAX_PART_UNITS {
        return Err(PathError::Guest(WinError::INVALID_PARAMETER));
    }
    if pattern.iter().any(|unit| *unit != STAR && *unit != QUESTION && forbidden(*unit)) || pattern.contains(&COLON) {
        return Err(PathError::Unsupported(Kernel32Case::UnusablePatternChar));
    }
    if matches!(pattern.last(), Some(&(DOT | SPACE))) {
        return Err(PathError::Unsupported(Kernel32Case::PatternEndsWithDotOrSpace));
    }
    Ok(Search { dir, pattern: Wtf8::from_units(pattern) })
}

/// 最後の部分が `.` か `..` の名前 `text` の分け方。他の名前と、ドライブの指定だけが付く名前は `None`。
///
/// # 契約
/// - 拒む: ディレクトリの部分は `resolve` と同じ。根を指す名前は FILE_NOT_FOUND (guest/findfilew.golden の dots.root)
/// - 後: 指すディレクトリの親と、その名前 (guest/findfilew.golden の dots.here・dots.up) @test(search_names_split_like_windows) @test(sake::guests findfilew::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(search_names_split_like_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み分けるだけ)
fn search_dots(text: &[u16], current: &HostPath) -> Option<Result<Search, PathError>> {
    let last = text.rsplit(|unit| separator(*unit)).next()?;
    if !matches!(last, [DOT] | [DOT, DOT]) {
        return None;
    }
    Some(resolve_units(text, current).and_then(|full| match full.parts().split_last() {
        Some((name, parents)) => Ok(Search { dir: HostPath::new(parents.to_vec()), pattern: name.clone() }),
        None => Err(PathError::Guest(WinError::FILE_NOT_FOUND)),
    }))
}

/// 型紙の一文字 (Windows の FindFirstFile が NT の型紙へ変えたもの)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Glob {
    /// 普通の符号点 (大文字と小文字を区別しない)。
    Char(CodePoint),
    /// `*`: 何文字でも。
    Star,
    /// `*` の後が `.` (DOS_STAR): 名前の最後の `.` の手前までの何文字でも。
    DosStar,
    /// `?` (DOS_QM): 一文字。`.` か名前の終わりでは 0 文字。
    DosQm,
    /// `?`・`*` の前の `.` (DOS_DOT): `.` か、名前の終わりの 0 文字。
    DosDot,
}

/// 型紙 `pattern` を NT の型紙にする (`*.*` は `*`、`?` は DOS_QM、`?`・`*` の前の `.` は DOS_DOT、`.` の前の `*` は DOS_STAR)。
///
/// # 契約
/// - 後: 各々の文字を変えた型紙 @test(dos_wildcards_match_like_windows)
fn globs(pattern: &Wtf8) -> Vec<Glob> {
    let codes: Vec<CodePoint> = pattern.code_points();
    if codes.iter().map(|code| code.ascii()).eq([Some(b'*'), Some(b'.'), Some(b'*')]) {
        return vec![Glob::Star];
    }
    let mut out = Vec::with_capacity(codes.len());
    for (at, code) in codes.iter().enumerate() {
        let next = codes.get(at.saturating_add(1)).and_then(|next| next.ascii());
        out.push(match (code.ascii(), next) {
            (Some(b'?'), _) => Glob::DosQm,
            (Some(b'.'), Some(b'?' | b'*')) => Glob::DosDot,
            (Some(b'*'), Some(b'.')) => Glob::DosStar,
            (Some(b'*'), _) => Glob::Star,
            (_, _) => Glob::Char(*code),
        });
    }
    out
}

/// 符号点が ASCII の `byte` か。
///
/// # 契約
/// - 後: ASCII の文字 `byte` の符号点なら真 @test(dos_wildcards_match_like_windows)
///
/// 篩型で絞らない: 符号点とバイトはどの値でも (比べるだけ)
fn is_ascii(code: CodePoint, byte: u8) -> bool {
    code.ascii() == Some(byte)
}

/// NT の型紙 `globs` が名前 `name` (符号点の並び) に合うか。
///
/// # 契約
/// - 後: 各々の型紙の文字の決まりで名前の全てに合えば真 (普通の符号点は名前の照合の大文字の表 [`fold_code_point`] で比べる) @test(dos_wildcards_match_like_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
fn glob_matches(globs: &[Glob], name: &[CodePoint]) -> bool {
    let Some((first, rest)) = globs.split_first() else { return name.is_empty() };
    match first {
        Glob::Star => (0..=name.len()).any(|at| glob_matches(rest, name.get(at..).absent_default(Absent::PastEnd))),
        Glob::DosStar => {
            let limit = name.iter().rposition(|code| is_ascii(*code, b'.')).absent(Absent::NotFound, name.len());
            (0..=limit).any(|at| glob_matches(rest, name.get(at..).absent_default(Absent::PastEnd)))
        }
        Glob::DosQm => match name.split_first() {
            None => glob_matches(rest, name),
            Some((code, _)) if is_ascii(*code, b'.') => glob_matches(rest, name),
            Some((_, after)) => glob_matches(rest, after),
        },
        Glob::DosDot => match name.split_first() {
            None => glob_matches(rest, name),
            Some((code, after)) if is_ascii(*code, b'.') => glob_matches(rest, after),
            Some(_) => false,
        },
        Glob::Char(c) => match name.split_first() {
            Some((got, after)) => fold_code_point(*got) == fold_code_point(*c) && glob_matches(rest, after),
            None => false,
        },
    }
}

/// FindFirstFileA の型紙 `pattern` が名前 `name` に合うか。
///
/// # 契約
/// - 後: 型紙を NT の型紙にして名前に合えば真 (guest/findfile.golden の all・txt・five・dotted・none) @test(dos_wildcards_match_like_windows)
#[must_use]
pub fn matches(pattern: &Wtf8, name: &Wtf8) -> bool {
    let name: Vec<CodePoint> = name.code_points();
    glob_matches(&globs(pattern), &name)
}

/// NTFS の名前の順の鍵 (大文字にした UTF-16 の並び)。
///
/// # 契約
/// - 後: 各々の UTF-16 の単位を測った大文字の表で写した並び @test(dos_wildcards_match_like_windows)
#[must_use]
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
pub fn ntfs_order(name: &Wtf8) -> Vec<u16> {
    name.to_units().into_iter().map(crate::host::fold_unit).collect()
}

impl crate::win::Windows {
    /// 今のディレクトリ (相対の名前の始まる所)。
    #[must_use]
    pub const fn current_dir(&self) -> &HostPath {
        &self.own.kernel32.current_dir
    }
}
