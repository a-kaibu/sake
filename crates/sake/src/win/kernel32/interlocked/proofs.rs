//! InitializeSListHead が書く空のリストの頭 (`empty_slist_header`) の性質。ゲストのメモリへの書き込みと Windows
//! 実機との照合は guest/sysmisc.c の縦断試験。

use super::{Change, empty_slist_header};

/// 範囲: InitializeSListHead の空の頭は次の項目・深さ・数が 0。
#[kani::proof]
#[kani::unwind(1)]
fn slist_empty_header() {
    let [n0, n1, n2, n3, d0, d1, c0, c1] = empty_slist_header();
    assert_eq!(u32::from_le_bytes([n0, n1, n2, n3]), 0);
    assert_eq!(u16::from_le_bytes([d0, d1]), 0);
    assert_eq!(u16::from_le_bytes([c0, c1]), 0);
}

/// 全ての値で: 足すのは 32 ビットで回る和で、増減は互いに逆になり、置き換えは書く値になる。
#[kani::proof]
#[kani::unwind(1)]
fn interlocked_values() {
    let old: u32 = kani::any();
    let value: u32 = kani::any();
    let up = Change::Add(1).after(old);
    assert_eq!(up, if old == u32::MAX { 0 } else { old + 1 });
    assert_eq!(Change::Add(1u32.wrapping_neg()).after(up), old);
    assert_eq!(Change::Add(value).after(old), ((u64::from(old) + u64::from(value)) & 0xFFFF_FFFF) as u32);
    assert_eq!(Change::Set(value).after(old), value);
}

/// 比べる交換は、前の値と同じ値なら新しい値、違えば前の値のまま。
#[kani::proof]
#[kani::unwind(1)]
fn interlocked_compared() {
    let old: u32 = kani::any();
    let value: u32 = kani::any();
    let comparand: u32 = kani::any();
    let after = Change::Compare { value, comparand }.after(old);
    assert_eq!(after, if old == comparand { value } else { old });
    kani::cover!(old == comparand && value != old, "書き換わる");
    kani::cover!(old != comparand, "そのまま");
}
