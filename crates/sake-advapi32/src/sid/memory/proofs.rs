//! メモリの中の SID の正しさと場所の証明 (`valid`・`sub_authority_at`・`bytes_needed`)。ゲストのメモリの読み書きは guest/sids.c の縦断試験。

use super::super::{sid_len, sub_authority_at};
use super::bytes_needed;

/// 全ての数で大きさは最後の部分の次の場所で、二つの大きさの関数は同じ。部分の場所は番号ごとに 4 バイトずつ進む。
#[kani::proof]
#[kani::unwind(1)]
fn sid_places() {
    let count: u8 = kani::any();
    assert_eq!(bytes_needed(count), sub_authority_at(0, u32::from(count)));
    assert_eq!(usize::try_from(bytes_needed(count)), Ok(sid_len(count)));
    let index: u32 = kani::any();
    assert_eq!(sub_authority_at(0, index.wrapping_add(1)), sub_authority_at(0, index).wrapping_add(4));
    assert_eq!(sub_authority_at(0, 0), 8);
}
