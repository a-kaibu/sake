//! InitializeSListHead が書く空のリストの頭 (`empty_slist_header`) の性質。ゲストのメモリへの書き込みと Windows
//! 実機との照合は guest/sysmisc.c の縦断試験。

use super::{compared, decreased, empty_slist_header, increased};

#[kani::proof]
#[kani::unwind(1)]
fn slist_empty_header() {
    let [n0, n1, n2, n3, d0, d1, c0, c1] = empty_slist_header();
    assert_eq!(u32::from_le_bytes([n0, n1, n2, n3]), 0);
    assert_eq!(u16::from_le_bytes([d0, d1]), 0);
    assert_eq!(u16::from_le_bytes([c0, c1]), 0);
}

/// 全ての値で: 増減は互いに逆で必ず変わり、比べる交換は同じときだけ書く値になる。
#[kani::proof]
#[kani::unwind(1)]
fn interlocked_values() {
    let old: u32 = kani::any();
    let value: u32 = kani::any();
    let comparand: u32 = kani::any();
    assert_eq!(decreased(increased(old)), old);
    assert_ne!(increased(old), old);
    let after = compared(old, value, comparand);
    assert_eq!(after, if old == comparand { value } else { old });
    kani::cover!(old == comparand && value != old, "書き換わる");
    kani::cover!(old != comparand, "そのまま");
}
