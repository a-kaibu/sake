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
use crate::text::{CodePoint, Wtf8};
use crate::win::kernel32::codepage::cp932::{Invalid, decode_one, is_lead};
use crate::win::kernel32::codepage::{oem437_unit, western_unit};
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
#[must_use]
pub const fn forbidden(unit: u16) -> bool {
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
/// `*` の字。
pub const STAR: u16 = 0x2A;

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
pub fn decode(name: &[u8], page: NamePage) -> Result<Vec<u16>, PathError> {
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
#[must_use]
pub fn is_device(part: &[u16]) -> bool {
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

/// 名前の部分の長さの上限 (NTFS の 255 単位)。
pub const MAX_PART_UNITS: usize = 255;

/// ドライブを除いた名前 `rest` に現在のディレクトリ `current` をつないだ、畳む前の長さが MAX_PATH に収まるか。
///
/// # 契約
/// - 後: 区切りで始まれば `C:` の後、他は現在のディレクトリと区切りの後につないだ長さが 259 単位以下か (`.` と `..` も数える、guest/attrlong.golden) @test(sake::path path::names_over_max_path_are_counted_before_folding) @test(sake::guests attrlong::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (長さを足すだけ)
pub fn within_max_path(rest: &[u16], current: &HostPath) -> bool {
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
pub fn resolve_units(text: &[u16], current: &HostPath) -> Result<HostPath, PathError> {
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

impl crate::win::Windows {
    /// 今のディレクトリ (相対の名前の始まる所)。
    #[must_use]
    pub const fn current_dir(&self) -> &HostPath {
        &self.own.kernel32.current_dir
    }
}
