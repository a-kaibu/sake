//! Win32 のファイル名から、記憶域の根からの道筋を作る。
//!
//! 扱うのは、ASCII だけの、現在のディレクトリからの相対名と `C:\` からの絶対名である。
//! 現在のディレクトリは `C:\` で、記憶域の根に対応する。それ以外の形は、エラーコードが
//! 決まっているものはそれを、決めていないものは対応範囲の外であることを返す。

use crate::host::HostPath;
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
/// - 後: `byte` が名前に使えない文字 (NUL を含む制御文字、`<>"|?*`) か。NUL はゲストの文字列の終わりなので名前の中には来ないが、切れ端で渡された名前の中の NUL も拒む
const fn forbidden(byte: u8) -> bool {
    matches!(byte, 0x00..=0x1F | b'<' | b'>' | b'"' | b'|' | b'?' | b'*')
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
    let (head, digit) = stem.split_at(stem.len().min(3));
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
/// - 拒む: 空の名前は PATH_NOT_FOUND、使えない文字は INVALID_NAME (ゲストへ返す)。MAX_PATH を超える、ASCII でない、UNC、C: 以外のドライブ、ドライブの相対名、ストリーム、点か空白で終わる、DOS のデバイスの名前は扱わない
/// - 後: `.` と空の部分を除き `..` で一つ戻した、C: の根からの部分の並び @test(names_fold_dots_like_the_model)
/// - 失敗: 何も変えない @test(any_name_is_plain_parts_or_refused)
pub fn resolve(name: &[u8]) -> Result<HostPath, PathError> {
    if name.is_empty() {
        return Err(PathError::Guest(WinError::PATH_NOT_FOUND));
    }
    if name.len() > MAX_PATH_CHARS {
        return Err(PathError::Unsupported("MAX_PATH を超える名前"));
    }
    if !name.is_ascii() {
        return Err(PathError::Unsupported("ASCII 以外の文字を含む名前"));
    }
    let text = std::str::from_utf8(name).map_err(|_| PathError::Unsupported("ASCII 以外の文字を含む名前"))?;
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
            if !matches!(bytes.get(2), Some(b'\\' | b'/')) {
                return Err(PathError::Unsupported("ドライブごとの現在のディレクトリからの相対名"));
            }
            text.get(2..).unwrap_or_default()
        }
        _ => text,
    };
    let mut parts: Vec<String> = Vec::new();
    for part in rest.split(separator) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => {
                if part.bytes().any(forbidden) {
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
