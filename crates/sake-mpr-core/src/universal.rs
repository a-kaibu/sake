//! `WNetGetUniversalNameA`・`W` (Windows 実機 guest/wnetname.golden・x64wnetname.golden)。
//!
//! 網のドライブは無いので、どの道筋にも網の名前は無い。答えは道筋の形と段で決まり、入れ物と大きさの出力には書かない。
//! UNC の道筋も、相手が在っても ERROR_BAD_DEVICE になる (実機の `\\localhost\C$` で測った)。

#[cfg(test)]
mod tests;

use sake_winapi::args::{Ansi, InfoClass, TextIn, Wide};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::MprCase;

/// UNIVERSAL_NAME_INFO_LEVEL。
const UNIVERSAL: u32 = 1;
/// REMOTE_NAME_INFO_LEVEL。
const REMOTE: u32 = 2;

/// 道筋の先頭の 2 単位。
#[derive(Clone, Copy, Debug)]
pub struct Head {
    /// 1 つ目の単位。
    pub first: u16,
    /// 2 つ目の単位 (道筋が 1 つ目で終われば 0)。
    pub second: u16,
}

/// 先頭が `head` の道筋を、段 `level` で尋ねた答え。
///
/// # 契約
/// - 後: ドライブの文字と `:` で始まらない道筋は ERROR_BAD_DEVICE、始まる道筋は段が 1 か 2 なら ERROR_NOT_CONNECTED、
///   ほかは ERROR_INVALID_LEVEL @test(the_drive_form_is_checked_before_the_level)
#[must_use]
pub const fn status(Head { first, second }: Head, level: u32) -> WinError {
    let letter = matches!(first, 0x41..=0x5A | 0x61..=0x7A);
    if !letter || second != 0x3A {
        WinError::BAD_DEVICE
    } else if level == UNIVERSAL || level == REMOTE {
        WinError::NOT_CONNECTED
    } else {
        WinError::INVALID_LEVEL
    }
}

/// `unit` 番目の単位を読んで答える。`unit` は文字列の終わりより後ろを読まない。
fn ask<const N: usize>(guest: &mut Guest<'_>, (path, level, size): (Va, u32, Va), unit: fn([u8; N]) -> u16) -> Result<Answer, Halt> {
    let error = if path.get() == 0 {
        WinError::INVALID_ADDRESS
    } else {
        let mut read = |at: Va| match guest.read::<N>(at) {
            Ok(bytes) => Ok(unit(bytes)),
            Err(Halt::Fault(_)) => Err(Halt::Refused(MprCase::UnreadablePath.into())),
            Err(halt) => Err(halt),
        };
        let first = read(path)?;
        let second = if first == 0 { 0 } else { read(Va::new(path.get().wrapping_add(if N == 1 { 1 } else { 2 })))? };
        match status(Head { first, second }, level) {
            // 大きさの出力が無いことは、道筋の形の後で、段より先に調べる。
            WinError::BAD_DEVICE => WinError::BAD_DEVICE,
            _ if size.get() == 0 => WinError::INVALID_ADDRESS,
            answer => answer,
        }
    };
    Ok(Answer::fail(error, error.number()))
}

/// `WNetGetUniversalNameA(lpLocalPath, dwInfoLevel, lpBuffer, lpBufferSize)`。
///
/// # Errors
///
/// 読めない道筋と、内部の障害。
pub fn universal_name_a(mut guest: Guest<'_>, (path, level, _buffer, size): (TextIn<Ansi>, InfoClass, Va, Va)) -> Result<Answer, Halt> {
    ask::<1>(&mut guest, (path.va(), level.0, size), |[byte]| u16::from(byte))
}

/// `WNetGetUniversalNameW(lpLocalPath, dwInfoLevel, lpBuffer, lpBufferSize)`。
///
/// # Errors
///
/// 読めない道筋と、内部の障害。
pub fn universal_name_w(mut guest: Guest<'_>, (path, level, _buffer, size): (TextIn<Wide>, InfoClass, Va, Va)) -> Result<Answer, Halt> {
    ask::<2>(&mut guest, (path.va(), level.0, size), u16::from_le_bytes)
}
