//! 書く前の道筋の用意の答えの Kani の検証。

use super::{Kind, WinError, answer};

#[kani::proof]
#[kani::unwind(1)]
fn shell_prepare_answers() {
    let first: bool = kani::any();
    assert_eq!(answer(Ok(Kind::Directory), first), Some((0, WinError::INVALID_PARAMETER)));
    assert_eq!(answer(Ok(Kind::File), first), None);
    let error = WinError::any(kani::any());
    let missing = error == WinError::FILE_NOT_FOUND || error == WinError::PATH_NOT_FOUND;
    let last = if first { WinError::SUCCESS } else { WinError::PATH_NOT_FOUND };
    assert_eq!(answer(Err(error), first), missing.then_some((0x8007_0003, last)));
}
