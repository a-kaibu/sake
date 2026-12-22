//! InitializeSListHead が書く空のリストの頭 (`empty_slist_header`) の性質。ゲストのメモリへの書き込みと Windows
//! 実機との照合は guest/sysmisc.c の縦断試験。

use super::empty_slist_header;

#[kani::proof]
#[kani::unwind(1)]
fn slist_empty_header() {
    let [n0, n1, n2, n3, d0, d1, c0, c1] = empty_slist_header();
    assert_eq!(u32::from_le_bytes([n0, n1, n2, n3]), 0);
    assert_eq!(u16::from_le_bytes([d0, d1]), 0);
    assert_eq!(u16::from_le_bytes([c0, c1]), 0);
}

/// 任意の三つの値で、前の値が比べる値と同じときだけ新しい値になること。
#[kani::proof]
#[kani::unwind(1)]
fn interlocked_compared() {
    let (old, value, comparand): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let got = super::compared(old, value, comparand);
    assert_eq!(got, if old == comparand { value } else { old });
}
