//! OVERLAPPED の位置の読み方 (`start`・`fits`) の性質。Windows 実機との照合は guest/overlapedge.c の縦断試験。

use super::{Start, Status, fits, start, transferred};
use crate::win::error::{STATUS_ACCESS_VIOLATION, WinError};

/// 負の位置は、今の位置 (-2) と書き込みの追記 (-1) の他は断る。0 以上はそのままの位置で、終わりは符号つきの 64 ビットに収まるものだけ。
#[kani::proof]
#[kani::unwind(1)]
fn overlapped_offsets_are_signed() {
    let low: u32 = kani::any();
    let high: u32 = kani::any();
    let reading: bool = kani::any();
    let at = u64::from(high) * 0x1_0000_0000 + u64::from(low);
    let answer = start([low, high], reading);
    if at < 1 << 63 {
        assert_eq!(answer, Some(Start::At(at)));
    } else if at == u64::MAX - 1 {
        assert_eq!(answer, Some(Start::Here));
    } else if at == u64::MAX && !reading {
        assert_eq!(answer, Some(Start::End));
    } else {
        assert_eq!(answer, None);
    }
    let len: u32 = kani::any();
    assert_eq!(fits(at, len), u128::from(at) + u128::from(len) < 1 << 63);
}

/// 記憶域の読み書きの結果は、同じ最後のエラーの NTSTATUS になる。
#[kani::proof]
#[kani::unwind(5)]
fn settled_transfers_keep_their_error() {
    for status in [Status::Success, Status::EndOfFile, Status::Cancelled, Status::AccessDenied] {
        assert_eq!(transferred(status.error()), status.code());
    }
    assert_eq!(transferred(Some(WinError::CLOSED_FIND)), STATUS_ACCESS_VIOLATION);
}
