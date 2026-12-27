//! 待てないハンドルの答えの性質。Windows 実機との照合は guest/waittimer.c の縦断試験。

use super::{STATUS_ACCESS_DENIED, STATUS_INVALID_HANDLE, refusal, unwaitable};
use sake::win::cases::Kernel32Case;
use sake::win::kernel32::wait::{Unwaitable, Waitable};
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

/// スレッドの置き場の待ちは、待てないハンドルを、無いものと権利の無いもので別の状態で断り、扱わない使い方をそのまま知らせる。
#[kani::proof]
#[kani::unwind(1)]
fn pool_wait_refusals() {
    let handle = [Unwaitable::Missing, Unwaitable::Section, Unwaitable::Forbidden][usize::from(kani::any::<u8>() % 3)];
    let status = refusal(&Waitable::Failed(handle));
    assert_eq!(status == Ok(STATUS_INVALID_HANDLE), handle == Unwaitable::Missing);
    assert_eq!(status == Ok(STATUS_ACCESS_DENIED), handle != Unwaitable::Missing);
    assert_eq!(refusal(&Waitable::Refused(Kernel32Case::WaitToken)), Err(Kernel32Case::WaitToken));
}
