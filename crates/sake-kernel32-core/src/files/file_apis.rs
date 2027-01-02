//! A 版のファイルの関数の名前のコードページ (kernel32 の `SetFileApisToOEM`・`SetFileApisToANSI`・`AreFileApisANSI`)。
//!
//! `SetFileApisToOEM` の後は、受け取る名前だけを OEM のコードページで読む。返す名前 (`FindFirstFileA`・`GetCurrentDirectoryA`・
//! `GetFullPathNameA`・`GetModuleFileNameA`・`GetTempFileNameA`) は ANSI のまま (Windows 実機 guest/oemnames.golden と guest/oemmore.golden)。
//! 受け取る側が [`crate::files::names::NamePage`]、返す側が [`crate::codepage::CodePage`] を取るので、取り違えはコンパイルの誤りになる。
//! 環境変数の値・コマンド行・shell32 と winmm の名前は、いつも ANSI。

use sake_winapi::step::{Answer, Halt};

use crate::files::names::NameKind;
use crate::word::TRUE;

#[cfg(test)]
mod tests;

/// `AreFileApisANSI`: ANSI で読むなら TRUE、OEM で読むなら FALSE。最後のエラーは変えない (guest/sysmisc.golden の fileapis.ansi)。
///
/// # Errors
/// 止まらない。
#[expect(clippy::trivially_copy_pass_by_ref, reason = "処理は、表から状態を参照で受け取る")]
pub const fn are_file_apis_ansi(kind: &NameKind, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(kind.answer()))
}

/// `SetFileApisToANSI`: 受け取る名前を ANSI で読む。最後のエラーは変えない。
///
/// # Errors
/// 止まらない。
pub const fn set_file_apis_to_ansi(kind: &mut NameKind, (): ()) -> Result<Answer, Halt> {
    *kind = NameKind::Ansi;
    Ok(Answer::new(TRUE))
}

/// `SetFileApisToOEM`: 受け取る名前を OEM で読む。最後のエラーは変えない。
///
/// # Errors
/// 止まらない。
pub const fn set_file_apis_to_oem(kind: &mut NameKind, (): ()) -> Result<Answer, Halt> {
    *kind = NameKind::Oem;
    Ok(Answer::new(TRUE))
}
