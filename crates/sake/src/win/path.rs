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

use crate::host::HostPath;
use crate::run::CodePage;
use crate::win::codepage::cp932::{Encoded, Invalid, decode_one, encode, is_lead};
use crate::win::error::WinError;

/// 名前から道筋を作れなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathError {
    /// ゲストへ返すエラー。
    Guest(WinError),
    /// 対応範囲に無い形。
    Unsupported(&'static str),
}

/// 名前として使えない文字。
///
/// # 契約
/// - 前: なし
/// - 後: `c` が名前に使えない文字 (NUL を含む制御文字、`<>"|?*`) か。NUL はゲストの文字列の終わりなので名前の中には来ないが、切れ端で渡された名前の中の NUL も拒む
const fn forbidden(c: char) -> bool {
    matches!(c, '\u{0}'..='\u{1F}' | '<' | '>' | '"' | '|' | '?' | '*')
}

/// 名前のバイトを、既定の ANSI コードページ `code_page` の文字にする。
///
/// # 契約
/// - 前: なし
/// - 拒む: 1252 で ASCII でないバイトは扱わない
/// - 後: 932 は MultiByteToWideChar(932, 0) と同じ文字の列 (変換できない組は U+30FB) から、終わりの先頭のバイトだけの文字を除いたもの。1252 は ASCII のまま @test(shift_jis_names_decode_like_windows)
fn decode(name: &[u8], code_page: CodePage) -> Result<String, PathError> {
    match code_page {
        CodePage::Western if name.is_ascii() => Ok(name.iter().map(|byte| char::from(*byte)).collect()),
        CodePage::Western => Err(PathError::Unsupported("1252 で ASCII 以外の文字を含む名前")),
        CodePage::Japanese => {
            let mut text = String::with_capacity(name.len());
            let mut rest = name;
            while let Some((first, tail)) = rest.split_first() {
                // 終わりの先頭のバイトだけの文字は、Windows のファイルの関数が捨てる (MultiByteToWideChar は
                // U+30FB にする)。
                if tail.is_empty() && is_lead(*first) {
                    break;
                }
                let (unit, next) = decode_one(*first, tail, Invalid::Replace).map_err(|_| PathError::Unsupported("932 で読めない名前"))?;
                // 932 の表の文字は全て基本多言語面のサロゲートでない文字である。
                text.push(char::from_u32(u32::from(unit)).ok_or(PathError::Unsupported("932 の表のサロゲート"))?);
                rest = next;
            }
            Ok(text)
        }
    }
}

/// 拡張子を除いた名前が、DOS のデバイスの名前か。
///
/// # 契約
/// - 前: なし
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

/// Win32 のファイル名を解釈する。
///
/// # 契約
/// - 前: なし
/// - 拒む: 文字にして空の名前は PATH_NOT_FOUND、使えない文字は INVALID_NAME (ゲストへ返す)。MAX_PATH を超える、`decode` の扱わない、UNC、C: 以外のドライブ、ストリーム、点か空白で終わる、DOS のデバイスの名前は扱わない
/// - 後: `code_page` で文字にし、区切りか `C:\` で始まれば根から、他 (`C:名前` を含む) は現在のディレクトリ `current` から、`.` と空の部分を除き `..` で一つ戻した (根より上へは戻らない)、C: の根からの部分の並び @test(names_fold_dots_like_the_model)
/// - 失敗: 何も変えない @test(any_name_is_plain_parts_or_refused)
pub fn resolve(name: &[u8], code_page: CodePage, current: &HostPath) -> Result<HostPath, PathError> {
    if name.len() > MAX_PATH_CHARS {
        return Err(PathError::Unsupported("MAX_PATH を超える名前"));
    }
    let decoded = decode(name, code_page)?;
    if decoded.is_empty() {
        return Err(PathError::Guest(WinError::PATH_NOT_FOUND));
    }
    let text = decoded.as_str();
    let separator = |c: char| c == '\\' || c == '/';
    if text.starts_with(separator) && text.chars().nth(1).is_some_and(separator) {
        return Err(PathError::Unsupported("UNC とデバイスの名前空間"));
    }
    // 残りの切れ端の型紙 (`[drive, b':', tail @ ..]`) は Flux が扱えないので、位置で読む。
    let bytes = text.as_bytes();
    let rest = match (bytes.first(), bytes.get(1)) {
        (Some(drive), Some(b':')) if drive.is_ascii_alphabetic() => {
            if !drive.eq_ignore_ascii_case(&b'C') {
                return Err(PathError::Unsupported("C: 以外のドライブ"));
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
                    return Err(PathError::Unsupported("名前の中のコロン (ストリーム)"));
                }
                if part.ends_with(['.', ' ']) {
                    return Err(PathError::Unsupported("点または空白で終わる名前"));
                }
                if is_device(part) {
                    return Err(PathError::Unsupported("DOS のデバイスの名前"));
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
/// - 前: なし
/// - 拒む: そのコードページに無い文字は扱わない
/// - 後: 932 は WideCharToMultiByte(932, WC_NO_BEST_FIT_CHARS) と同じバイト、1252 は ASCII のまま @test(shift_jis_names_decode_like_windows)
fn encode_text(text: &str, code_page: CodePage) -> Result<Vec<u8>, PathError> {
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        match code_page {
            CodePage::Western => out.push(u8::try_from(c).ok().filter(u8::is_ascii).ok_or(PathError::Unsupported("1252 で ASCII 以外の文字"))?),
            CodePage::Japanese => {
                let unit = u16::try_from(u32::from(c)).map_err(|_| PathError::Unsupported("基本多言語面の外の文字"))?;
                match encode(unit, false) {
                    Encoded::One(byte) => out.push(byte),
                    Encoded::Two(lead, trail) => out.extend([lead, trail]),
                    Encoded::Default => return Err(PathError::Unsupported("932 に無い文字")),
                }
            }
        }
    }
    Ok(out)
}

/// `name` の、現在のディレクトリ `current` での完全な名前。
///
/// # 契約
/// - 前: なし
/// - 拒む: `resolve` の拒む名前と、根そのもの (部分の無い道筋) は扱わない
/// - 後: `C:\` に `resolve` の部分を `\` で繋ぎ、名前が区切りで終われば `\` を足したバイト。最後の部分の位置 (区切りで終われば無い)。日本語版 Windows 実機と同じ (guest/sjispath.ja-golden の full.*) @test(the_japanese_host_matches_japanese_windows)
pub fn full_name(name: &[u8], code_page: CodePage, current: &HostPath) -> Result<FullName, PathError> {
    let path = resolve(name, code_page, current)?;
    let Some((last, parents)) = path.parts().split_last() else {
        return Err(PathError::Unsupported("根の完全な名前"));
    };
    let trailing = decode(name, code_page)?.ends_with(['\\', '/']);
    let mut text = String::from("C:\\");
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
/// - 前: なし
/// - 拒む: `code_page` に無い文字は扱わない
/// - 後: 根は `C:\`、他は `C:\` に部分を `\` で繋いだバイト (終わりに区切りを付けない、guest/curdir.golden) @test(sake::curdir curdir::the_default_host_matches_windows)
pub fn current_name(current: &HostPath, code_page: CodePage) -> Result<Vec<u8>, PathError> {
    let text = format!("C:\\{}", current.parts().join("\\"));
    encode_text(&text, code_page)
}
