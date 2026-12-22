//! 錠の位置と長さの組み立ての性質。Windows 実機との照合は guest/filelock.c の縦断試験。

use super::{flush_refusal, wide};
use crate::win::error::WinError;

/// 位置と長さは、下と上の語をそのまま持つ。
#[kani::proof]
#[kani::unwind(1)]
fn file_lock_words() {
    let words: [u32; 4] = kani::any();
    let (start, len) = wide(words);
    let [low, high, short, long] = words;
    assert_eq!((start as u32, (start >> 32) as u32, len as u32, (len >> 32) as u32), (low, high, short, long));
}

/// 断らないのは書けるファイルだけで、ファイルでないものと書けないファイルのエラーは違う。
#[kani::proof]
#[kani::unwind(1)]
fn file_flush_refusal() {
    let writable: Option<bool> = kani::any();
    let expected = [Some(WinError::INVALID_HANDLE), Some(WinError::ACCESS_DENIED), None];
    let at = match writable {
        None => 0,
        Some(false) => 1,
        Some(true) => 2,
    };
    assert_eq!(Some(&flush_refusal(writable)), expected.get(at));
}
