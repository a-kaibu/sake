//! 16 ビットの Windows から残るファイルの関数のうち、開く・作る・位置を動かすもの (kernel32 の `_lopen`・`_lcreat`・`_llseek`)。
//!
//! どれも今のファイルの関数の上に乗る: `_lopen` は OPEN_EXISTING、`_lcreat` は CREATE_ALWAYS の CreateFileA、`_llseek` は上の
//! 半分の指し先の無い SetFilePointer。失敗は HFILE_ERROR (-1) で、INVALID_HANDLE_VALUE と同じ値 (guest/lfile.golden)。

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;

use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::files::chars::Chars;
use sake_kernel32_core::files::hfile::{Opening, SHARE_READ, SHARE_WRITE, created_attributes, open_mode};
use sake_kernel32_core::files::open::{CREATE_ALWAYS, GENERIC_READ, GENERIC_WRITE, OPEN_EXISTING};
use sake_winapi::args::{AccessMask, Flags, Handle, Hfile, Number, Offset, SeekOrigin};
use sake_winapi::guest::Va;
use sake_winapi::portable::SecurityIn;
use sake_winapi::step::{Answer, Halt};

use crate::opening::Creating;
use crate::opening::create::create_file;
use crate::releasing::{Releasing, close_handle};
use crate::seek::{Seeking, set_file_pointer};

/// FILE_ATTRIBUTE_NORMAL。
const NORMAL: u32 = 0x80;
/// SetFilePointer の起点の最も大きい値 (FILE_END)。
const LAST_ORIGIN: u32 = 2;
/// 失敗した関数の値 (HFILE_ERROR)。
const HFILE_ERROR: u32 = u32::MAX;

/// `_lopen(名前, 開き方)`: 在るファイルを [`open_mode`] の権利と共有で開く。開けなければ HFILE_ERROR。
///
/// # Errors
/// [`create_file`] の拒むもの。
pub fn lopen(state: &mut dyn Creating, (name, mode): (Va, Flags)) -> Result<Answer, Halt> {
    let Opening { access, share } = open_mode(mode.0);
    create_file(state, Chars::Ansi, (name, AccessMask(access), Flags(share), SecurityIn::narrow(Va::new(0)), Number(OPEN_EXISTING), Flags(NORMAL), Handle(0)))
}

/// `_lcreat(名前, 属性)`: ファイルを作るか空にして、読み書きに開く。MS-DOS のラベルのビットは読み捨てる。
///
/// # Errors
/// 測っていない属性と、[`create_file`] の拒むもの。
pub fn lcreat(state: &mut dyn Creating, (name, attributes): (Va, Flags)) -> Result<Answer, Halt> {
    let attributes = created_attributes(attributes.0).ok_or_else(|| Halt::Refused(Kernel32Case::OtherFileAttributes.into()))?;
    create_file(state, Chars::Ansi, (name, AccessMask(GENERIC_READ | GENERIC_WRITE), Flags(SHARE_READ | SHARE_WRITE), SecurityIn::narrow(Va::new(0)), Number(CREATE_ALWAYS), Flags(attributes), Handle(0)))
}

/// `_llseek(ファイル, 距離, 起点)`。起点が 0 から 2 でなければ、最後のエラーを変えずに HFILE_ERROR。
///
/// # Errors
/// [`set_file_pointer`] の拒むもの。
pub fn llseek(state: &mut dyn Seeking, (file, offset, origin): (Hfile, Offset, SeekOrigin)) -> Result<Answer, Halt> {
    if origin.0 > LAST_ORIGIN {
        return Ok(Answer::new(HFILE_ERROR));
    }
    set_file_pointer(state, (Handle(file.0), offset, Va::new(0), origin))
}

/// CloseHandle の答え `closed` の、`_lclose` の答え。
///
/// # 契約
/// - 後: FALSE は HFILE_ERROR、他は 0 @kani(hfile_closed) @test(sake::guests lfile::the_default_host_matches_windows)
const fn closed(closed: u32) -> u32 {
    if closed == 0 { HFILE_ERROR } else { 0 }
}

/// `_lclose(ファイル)`: CloseHandle で閉じる。閉じれば 0、断れば HFILE_ERROR (最後のエラーは CloseHandle のもの)。
///
/// # Errors
/// [`close_handle`] の拒むもの。
pub fn lclose(state: &mut dyn Releasing, (file,): (Hfile,)) -> Result<Answer, Halt> {
    let answer = close_handle(state, (Handle(file.0),))?;
    Ok(Answer { value: closed(answer.value), ..answer })
}
