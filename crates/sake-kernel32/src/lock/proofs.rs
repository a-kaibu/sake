//! 錠の位置と長さの組み立ての性質。Windows 実機との照合は guest/filelock.c の縦断試験。

use crate::lock::Flushes;
use crate::lock::flush_refusal;
use crate::lock::wide;
use sake::win::error::WinError;

/// 位置と長さは、下と上の語をそのまま持つ。
#[kani::proof]
#[kani::unwind(1)]
fn file_lock_words() {
    let words: [u32; 4] = kani::any();
    let (start, len) = wide(words);
    let [low, high, short, long] = words;
    assert_eq!((start as u32, (start >> 32) as u32, len as u32, (len >> 32) as u32), (low, high, short, long));
}

/// 断らないのは書いたものの渡っている相手だけで、書けないファイルと NUL のエラーは違う。
#[kani::proof]
#[kani::unwind(1)]
fn file_flush_refusal() {
    assert_eq!(flush_refusal(Flushes::Written), None);
    assert_eq!(flush_refusal(Flushes::ReadOnly), Some(WinError::ACCESS_DENIED));
    assert_eq!(flush_refusal(Flushes::Null), Some(WinError::INVALID_FUNCTION));
}
