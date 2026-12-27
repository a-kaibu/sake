//! 待てないハンドルの答えの性質。Windows 実機との照合は guest/waittimer.c の縦断試験。

use sake::win::kernel32::wait::Unwaitable;
use crate::wait::unwaitable;
use sake::win::error::WinError;

/// 無いハンドルと写像のハンドルは、別の最後のエラーで待ちに失敗する。
#[kani::proof]
#[kani::unwind(1)]
fn unwaitable_handles_fail_apart() {
    let handle = [Unwaitable::Missing, Unwaitable::Section, Unwaitable::Forbidden][usize::from(kani::any::<u8>() % 3)];
    let error = unwaitable(handle);
    assert_eq!(error == WinError::ACCESS_DENIED, handle != Unwaitable::Missing);
    assert_eq!(error == WinError::INVALID_HANDLE, handle == Unwaitable::Missing);
}
