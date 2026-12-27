//! スレッドの置き場の待ちが断る状態の性質。Windows 実機との照合は guest/tptimer.c の縦断試験。

use super::{STATUS_ACCESS_DENIED, STATUS_INVALID_HANDLE, Unwaitable, Waitable, refusal};
use sake::win::cases::Kernel32Case;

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
