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

use crate::win::cases::Kernel32Case;
use crate::host::HostPath;
use crate::run::CodePage;
use crate::win::kernel32::codepage::cp932::{Encoded, Invalid, decode_one, encode, is_lead};
use crate::win::kernel32::codepage::{western, western_unit};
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
///
/// # 契約
/// - 後: `c` が名前に使えない文字 (NUL を含む制御文字、`<>"|?*`) か。NUL はゲストの文字列の終わりなので名前の中には来ないが、切れ端で渡された名前の中の NUL も拒む
const fn forbidden(c: char) -> bool {
    matches!(c, '\u{0}'..='\u{1F}' | '<' | '>' | '"' | '|' | '?' | '*')
}

/// 名前のバイトを、既定の ANSI コードページ `code_page` の文字にする。
///
/// # 契約
/// - 拒む: 932 の置き換える変換が失敗するか、表の文字が代用対なら `Unsupported` (1252 は拒まない)
/// - 後: 932 は MultiByteToWideChar(932, 0) と同じ文字の列 (変換できない組は U+30FB) から、終わりの先頭のバイトだけの文字を除いたもの。1252 は MultiByteToWideChar(1252, 0) と同じ表の文字 @test(shift_jis_names_decode_like_windows) @test(western_names_follow_the_1252_table)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], CodePage) -> Result<String, PathError>)]
fn decode(name: &[u8], code_page: CodePage) -> Result<String, PathError> {
    match code_page {
        // 表の文字はどれも代用対でないので、置き換えは起きない。
        CodePage::Western => Ok(String::from_utf16_lossy(&name.iter().map(|byte| western_unit(*byte)).collect::<Vec<u16>>())),
        CodePage::Japanese => {
            let mut text = String::with_capacity(name.len());
            let mut rest = name;
            while let Some((first, tail)) = rest.split_first() {
                // 終わりの先頭のバイトだけの文字は、Windows のファイルの関数が捨てる (MultiByteToWideChar は
                // U+30FB にする)。
                if tail.is_empty() && is_lead(*first) {
                    break;
                }
                let (unit, next) = decode_one(*first, tail, Invalid::Replace).map_err(|_| PathError::Unsupported(Kernel32Case::NameUnreadableIn932))?;
                // 932 の表の文字は全て基本多言語面のサロゲートでない文字である。
                text.push(char::from_u32(u32::from(unit)).ok_or(PathError::Unsupported(Kernel32Case::SurrogateIn932Table))?);
                rest = next;
            }
            Ok(text)
        }
    }
}

/// 拡張子を除いた名前が、DOS のデバイスの名前か。
///
/// # 契約
/// - 後: 拡張子と後ろの空白を除いた名前が DOS のデバイスの名前 (CON、PRN、AUX、NUL、CONIN$、CONOUT$、COM1-9、LPT1-9。大文字小文字を区別しない) か
fn is_device(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part).trim_end_matches(' ');
    const FIXED: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];
    if FIXED.iter().any(|name| stem.eq_ignore_ascii_case(name)) {
        return true;
    }
    // 名前は ASCII でない文字も含むので、バイトの位置ではなく文字で切る。
    let (head, digit) = stem.char_indices().nth(3).map_or((stem, ""), |(at, _)| stem.split_at(at));
    (head.eq_ignore_ascii_case("COM") || head.eq_ignore_ascii_case("LPT"))
        && digit.len() == 1
        && digit.bytes().all(|byte| byte.is_ascii_digit() && byte != b'0')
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
#[flux_rs::sig(fn(&[u8]) -> bool)]
#[must_use]
pub fn absent_device(name: &[u8]) -> bool {
    // 残りの切れ端の型紙 (`[first, second, b'.', third, rest @ ..]`) は Flux が扱えないので、位置で読む。
    let separator = |byte: u8| byte == b'\\' || byte == b'/';
    let (Some(&first), Some(&second), Some(&dot), Some(&third), Some(rest)) = (name.first(), name.get(1), name.get(2), name.get(3), name.get(4..)) else { return false };
    separator(first) && separator(second) && dot == b'.' && separator(third) && ABSENT_DEVICES.iter().any(|device| device.eq_ignore_ascii_case(rest))
}

/// Win32 のファイル名を解釈する。
///
/// # 契約
/// - 拒む: 文字にして空の名前は PATH_NOT_FOUND、使えない文字は INVALID_NAME (ゲストへ返す)。MAX_PATH を超える、`decode` の扱わない、UNC、C: 以外のドライブ、ストリーム、点か空白で終わる、DOS のデバイスの名前は扱わない
/// - 後: `code_page` で文字にし、区切りか `C:\` で始まれば根から、他 (`C:名前` を含む) は現在のディレクトリ `current` から、`.` と空の部分を除き `..` で一つ戻した (根より上へは戻らない)、C: の根からの部分の並び @test(names_fold_dots_like_the_model)
/// - 失敗: 何も変えない @test(any_name_is_plain_parts_or_refused)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], CodePage, &HostPath) -> Result<HostPath, PathError>)]
pub fn resolve(name: &[u8], code_page: CodePage, current: &HostPath) -> Result<HostPath, PathError> {
    if name.len() > MAX_PATH_CHARS {
        return Err(PathError::Unsupported(Kernel32Case::NameOverMaxPath));
    }
    let decoded = decode(name, code_page)?;
    if decoded.is_empty() {
        return Err(PathError::Guest(WinError::PATH_NOT_FOUND));
    }
    resolve_text(&decoded, current)
}

/// UTF-16 の名前 (W 版の関数) を文字にした `text` を、現在のディレクトリ `current` から解釈する。
///
/// # 契約
/// - 拒む: 空の名前は PATH_NOT_FOUND。他は `resolve` と同じ
/// - 後: `resolve` と同じ部分の並び (A 版の関数は名前を UTF-16 にしてから W 版と同じに読む) @test(sake::guests widefiles::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(sake::guests widefiles::the_default_host_matches_windows)
pub fn resolve_wide(text: &str, current: &HostPath) -> Result<HostPath, PathError> {
    if text.is_empty() {
        return Err(PathError::Guest(WinError::PATH_NOT_FOUND));
    }
    resolve_text(text, current)
}

/// 文字にした空でない名前 `text` を、現在のディレクトリ `current` から解釈する。
///
/// # 契約
/// - 拒む: `resolve` と同じ (使えない文字は INVALID_NAME、UNC、C: 以外のドライブ、ストリーム、点か空白で終わる、DOS のデバイスの名前は扱わない)
/// - 後: `resolve` と同じ部分の並び @test(names_fold_dots_like_the_model)
/// - 失敗: 何も変えない
fn resolve_text(text: &str, current: &HostPath) -> Result<HostPath, PathError> {
    let separator = |c: char| c == '\\' || c == '/';
    if text.starts_with(separator) && text.chars().nth(1).is_some_and(separator) {
        return Err(PathError::Unsupported(Kernel32Case::UncOrDeviceNamespace));
    }
    // 残りの切れ端の型紙 (`[drive, b':', tail @ ..]`) は Flux が扱えないので、位置で読む。
    let bytes = text.as_bytes();
    let rest = match (bytes.first(), bytes.get(1)) {
        (Some(drive), Some(b':')) if drive.is_ascii_alphabetic() => {
            if !drive.eq_ignore_ascii_case(&b'C') {
                return Err(PathError::Unsupported(Kernel32Case::DriveOtherThanC));
            }
            text.get(2..).unwrap_or_default()
        }
        _ => text,
    };
    let mut parts: Vec<String> = if rest.starts_with(separator) { Vec::new() } else { current.parts().to_vec() };
    for part in rest.split(separator) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => {
                if part.chars().any(forbidden) {
                    return Err(PathError::Guest(WinError::INVALID_NAME));
                }
                if part.contains(':') {
                    return Err(PathError::Unsupported(Kernel32Case::ColonInName));
                }
                if part.ends_with(['.', ' ']) {
                    return Err(PathError::Unsupported(Kernel32Case::NameEndsWithDotOrSpace));
                }
                if is_device(part) {
                    return Err(PathError::Unsupported(Kernel32Case::DosDeviceName));
                }
                parts.push(part.to_owned());
            }
        }
    }
    Ok(HostPath::new(parts))
}

/// 完全な名前 (`GetFullPathNameA` の答え)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FullName {
    /// `C:\` から始まる名前のバイト (終わりの 0 を含めない)。
    pub bytes: Vec<u8>,
    /// 最後の部分の始まりのバイトの位置。名前が区切りで終わるときは無い。
    pub part: Option<usize>,
}

/// 文字を既定の ANSI コードページ `code_page` のバイトにする。
///
/// # 契約
/// - 拒む: そのコードページに無い文字は扱わない (最も近い文字への置き換えは測っていない)
/// - 後: 932 は WideCharToMultiByte(932, WC_NO_BEST_FIT_CHARS) と同じバイト、1252 は表のそのままの対応 @test(shift_jis_names_decode_like_windows) @test(western_names_follow_the_1252_table)
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
#[flux_rs::spec(fn(&str, CodePage) -> Result<Vec<u8>, PathError>)]
pub fn encode_text(text: &str, code_page: CodePage) -> Result<Vec<u8>, PathError> {
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        match code_page {
            CodePage::Western => out.push(u16::try_from(u32::from(c)).ok().and_then(western).ok_or(PathError::Unsupported(Kernel32Case::CharNotIn1252))?),
            CodePage::Japanese => {
                let unit = u16::try_from(u32::from(c)).map_err(|_| PathError::Unsupported(Kernel32Case::CharOutsideBmp))?;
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

/// `name` の、現在のディレクトリ `current` での完全な名前。
///
/// # 契約
/// - 拒む: `resolve` の拒む名前と、根そのもの (部分の無い道筋) は扱わない
/// - 後: `C:\` (名前が小文字の `c:` で始まれば `c:\`) に `resolve` の部分を `\` で繋ぎ、名前が区切りで終われば `\` を足したバイト。最後の部分の位置 (区切りで終われば無い)。日本語版 Windows 実機と同じ (guest/sjispath.ja-golden の full.*) @test(the_japanese_host_matches_japanese_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], CodePage, &HostPath) -> Result<FullName, PathError>)]
pub fn full_name(name: &[u8], code_page: CodePage, current: &HostPath) -> Result<FullName, PathError> {
    let path = resolve(name, code_page, current)?;
    let Some((last, parents)) = path.parts().split_last() else {
        return Err(PathError::Unsupported(Kernel32Case::RootFullName));
    };
    let decoded = decode(name, code_page)?;
    let trailing = decoded.ends_with(['\\', '/']);
    // 名前が書いたドライブの文字の大文字と小文字を保つ (guest/temppath.golden の tmp_forward: "c:/" は "c:\\")。
    let mut text = String::from(if decoded.starts_with("c:") { "c:\\" } else { "C:\\" });
    for parent in parents {
        text.push_str(parent);
        text.push('\\');
    }
    let before = encode_text(&text, code_page)?.len();
    text.push_str(last);
    if trailing {
        text.push('\\');
    }
    Ok(FullName { bytes: encode_text(&text, code_page)?, part: (!trailing).then_some(before) })
}

/// 現在のディレクトリ `current` の名前 (`GetCurrentDirectoryA` の答え)。
///
/// # 契約
/// - 拒む: `code_page` に無い文字は扱わない
/// - 後: 根は `C:\`、他は `C:\` に部分を `\` で繋いだバイト (終わりに区切りを付けない、guest/curdir.golden) @test(sake::guests curdir::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
#[flux_rs::spec(fn(&HostPath, CodePage) -> Result<Vec<u8>, PathError>)]
pub fn current_name(current: &HostPath, code_page: CodePage) -> Result<Vec<u8>, PathError> {
    let text = format!("C:\\{}", current.parts().join("\\"));
    encode_text(&text, code_page)
}

/// FindFirstFileA の名前を分けた結果: 探すディレクトリと、最後の部分の型紙。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Search {
    /// 探すディレクトリ。
    pub dir: HostPath,
    /// 最後の部分 (`*` と `?` を含みうる)。
    pub pattern: String,
}

/// FindFirstFileA の名前 `name` を、探すディレクトリと型紙に分ける。
///
/// # 契約
/// - 拒む: 空の名前は PATH_NOT_FOUND、区切りで終わる名前は INVALID_PARAMETER (ゲストへ返す、guest/findfile.golden の empty_pattern・trailing)。ディレクトリの部分は `resolve` と同じ。型紙の `*`・`?` 以外の使えない文字、コロン、点か空白で終わる型紙、`.`・`..` だけの型紙、区切りの無い `C:` の名前は扱わない
/// - 後: 最後の区切りまでを `resolve` で解釈したディレクトリ (区切りが無ければ現在のディレクトリ) と、その後ろの型紙 @test(search_names_split_like_windows)
/// - 失敗: 何も変えない @test(search_names_split_like_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], CodePage, &HostPath) -> Result<Search, PathError>)]
pub fn search(name: &[u8], code_page: CodePage, current: &HostPath) -> Result<Search, PathError> {
    if name.len() > MAX_PATH_CHARS {
        return Err(PathError::Unsupported(Kernel32Case::NameOverMaxPath));
    }
    let text = decode(name, code_page)?;
    if text.is_empty() {
        return Err(PathError::Guest(WinError::PATH_NOT_FOUND));
    }
    let separator = |c: char| c == '\\' || c == '/';
    let (dir, pattern) = match text.rfind(separator) {
        Some(at) => {
            let (head, tail) = text.split_at(at);
            (resolve_text(&format!("{head}\\"), current)?, tail.get(1..).unwrap_or_default())
        }
        None if text.chars().nth(1) == Some(':') => return Err(PathError::Unsupported(Kernel32Case::DriveWithoutSeparator)),
        None => (current.clone(), text.as_str()),
    };
    if pattern.is_empty() {
        return Err(PathError::Guest(WinError::INVALID_PARAMETER));
    }
    if pattern.chars().any(|c| c != '*' && c != '?' && forbidden(c)) || pattern.contains(':') {
        return Err(PathError::Unsupported(Kernel32Case::UnusablePatternChar));
    }
    if pattern.ends_with(['.', ' ']) {
        return Err(PathError::Unsupported(Kernel32Case::PatternEndsWithDotOrSpace));
    }
    Ok(Search { dir, pattern: pattern.to_owned() })
}

/// 型紙の一文字 (Windows の FindFirstFile が NT の型紙へ変えたもの)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Glob {
    /// 普通の文字 (大文字と小文字を区別しない)。
    Char(char),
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
fn globs(pattern: &str) -> Vec<Glob> {
    if pattern == "*.*" {
        return vec![Glob::Star];
    }
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = Vec::with_capacity(chars.len());
    for (at, c) in chars.iter().enumerate() {
        let next = chars.get(at.saturating_add(1)).copied();
        out.push(match (*c, next) {
            ('?', _) => Glob::DosQm,
            ('.', Some('?' | '*')) => Glob::DosDot,
            ('*', Some('.')) => Glob::DosStar,
            ('*', _) => Glob::Star,
            (other, _) => Glob::Char(other),
        });
    }
    out
}

/// 一文字を大文字にした形 (NTFS の大文字の表の照合。`crate::host::fold_name` と同じ表)。
///
/// # 契約
/// - 後: 基本多言語面の文字は測った大文字の表で写した文字、補助面の文字はそのまま @test(dos_wildcards_match_like_windows) @test(sake::guests namecase::the_default_host_matches_windows)
fn upper(c: char) -> char {
    crate::host::fold_char(c)
}

/// NT の型紙 `globs` が名前 `name` に合うか。
///
/// # 契約
/// - 後: 各々の型紙の文字の決まりで名前の全てに合えば真 @test(dos_wildcards_match_like_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[Glob], &[char]) -> bool)]
fn glob_matches(globs: &[Glob], name: &[char]) -> bool {
    let Some((first, rest)) = globs.split_first() else { return name.is_empty() };
    match first {
        Glob::Star => (0..=name.len()).any(|at| glob_matches(rest, name.get(at..).unwrap_or_default())),
        Glob::DosStar => {
            let limit = name.iter().rposition(|c| *c == '.').unwrap_or(name.len());
            (0..=limit).any(|at| glob_matches(rest, name.get(at..).unwrap_or_default()))
        }
        Glob::DosQm => match name.split_first() {
            None | Some(('.', _)) => glob_matches(rest, name),
            Some((_, after)) => glob_matches(rest, after),
        },
        Glob::DosDot => match name.split_first() {
            None => glob_matches(rest, name),
            Some(('.', after)) => glob_matches(rest, after),
            Some(_) => false,
        },
        Glob::Char(c) => match name.split_first() {
            Some((got, after)) => upper(*got) == upper(*c) && glob_matches(rest, after),
            None => false,
        },
    }
}

/// FindFirstFileA の型紙 `pattern` が名前 `name` に合うか。
///
/// # 契約
/// - 後: 型紙を NT の型紙にして名前に合えば真 (guest/findfile.golden の all・txt・five・dotted・none) @test(dos_wildcards_match_like_windows)
#[must_use]
pub fn matches(pattern: &str, name: &str) -> bool {
    let name: Vec<char> = name.chars().collect();
    glob_matches(&globs(pattern), &name)
}

/// NTFS の名前の順の鍵 (大文字にした UTF-16 の並び)。
///
/// # 契約
/// - 後: 各々の UTF-16 の単位を測った大文字の表で写した並び @test(dos_wildcards_match_like_windows)
#[must_use]
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
#[flux_rs::spec(fn(&str) -> Vec<u16>)]
pub fn ntfs_order(name: &str) -> Vec<u16> {
    name.encode_utf16().map(crate::host::fold_unit).collect()
}
