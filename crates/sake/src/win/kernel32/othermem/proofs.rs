//! 他のプロセスのメモリの関数の判断の証明。

use super::{LANE, Writing, can_query, smeared, step, whole, writing};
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
#[kani::unwind(7)]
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

/// 全ての残り: 次に読む長さは残りを超えない。全ての内容と写す先の端数: 重ならない写しは、写し元のまま。
#[kani::proof]
#[kani::unwind(101)]
fn copy_steps_and_whole_copies() {
    let rest: usize = kani::any();
    let next = step(rest);
    assert!(next <= rest && (next != 0 || rest < LANE) && (next == 64 || rest < 64));
    let (byte, at, skew): (u8, usize, usize) = (kani::any(), kani::any(), kani::any());
    kani::assume(at < 100 && skew < LANE);
    let mut source = [0_u8; 100];
    source[at] = byte;
    let copied = smeared(&source, 100, skew);
    assert!(copied.len() == 100 && copied[at] == byte);
}
