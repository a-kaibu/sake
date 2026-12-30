//! 錠の位置と長さと旗の性質。Windows 実機との照合は guest/filelock.c の縦断試験。

use super::{asked, wide};
use crate::files::Hold;

/// 位置と長さは、下と上の語をそのまま持つ。
#[kani::proof]
#[kani::unwind(1)]
fn file_lock_words() {
    let words: [u32; 4] = kani::any();
    let (start, len) = wide(words);
    let [low, high, short, long] = words;
    assert_eq!((start as u32, (start >> 32) as u32, len as u32, (len >> 32) as u32), (low, high, short, long));
}

/// 下の二つのビットだけが掛け方と待ち方を決める。
#[kani::proof]
#[kani::unwind(1)]
fn lock_flags_choose_the_hold() {
    let flags: u32 = kani::any();
    let (hold, at_once) = asked(flags);
    assert_eq!(flags & 3, u32::from(at_once) + if hold == Hold::Exclusive { 2 } else { 0 });
}
