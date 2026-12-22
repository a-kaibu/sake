//! 他のプロセスのメモリの関数の判断の証明。

use super::{PAGE, Writing, can_query, piece, whole, writing};
use crate::win::error::WinError;

/// 全ての権利: 問う権利のどちらかか、操作と書く権利の両方があるときに限って問える。全て写したときに限って成功。
#[kani::proof]
#[kani::unwind(1)]
fn memory_rights() {
    let access: u32 = kani::any();
    let allowed = access & 0x400 != 0 || access & 0x1000 != 0 || (access & 0x08 != 0 && access & 0x20 != 0);
    assert_eq!(can_query(access), if allowed { Ok(()) } else { Err(WinError::ACCESS_DENIED) });
    let (done, size): (u32, u32) = (kani::any(), kani::any());
    assert_eq!(whole(done, size).is_ok(), done == size);
}

/// 全ての権限: 見張りは、書ける権限では扱いを変えず、実行のページでは書き込みを飛ばさせ、断る権限は断るまま。
#[kani::proof]
#[kani::unwind(1)]
fn writing_by_protection() {
    let protect: u32 = kani::any();
    let guarded = writing(protect | 0x100);
    match writing(protect & !0x100) {
        Writing::Opened => assert_eq!(guarded, Writing::Skipped),
        way => assert_eq!(guarded, way),
    }
    assert_eq!([writing(0x01), writing(0x02), writing(0x102)], [Writing::Refused; 3]);
    assert_eq!([writing(0x04), writing(0x08), writing(0x40), writing(0x80), writing(0x104), writing(0x140)], [Writing::Plain; 6]);
    assert_eq!([writing(0x10), writing(0x20)], [Writing::Opened; 2]);
}

/// 全ての番地と残り: 一度に写す長さは 0 でなく、残りを超えず、ページの境をまたがず、写し元の後ろに重なる先へは届いた所までしか読まない。
#[kani::proof]
#[kani::unwind(1)]
fn pieces_stay_in_a_page() {
    let (from, to, rest): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    kani::assume(rest != 0);
    let len = piece(from, to, rest);
    assert!(len != 0 && len <= rest);
    assert!(u64::from(to % PAGE) + u64::from(len) <= u64::from(PAGE));
    assert!(to <= from || u64::from(from) + u64::from(len) <= u64::from(to));
}
