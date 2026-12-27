//! 一方向のリストの頭 (`Head`) の性質。ゲストのメモリの項目と Windows 実機との照合は guest/slist.c の縦断試験。

use super::Head;
use sake_winapi::guest::Va;

/// どの頭でも、バイトへ往復し、入れて取れば元に戻り、空にすれば先頭も深さも無い。
#[kani::proof]
#[kani::unwind(9)]
fn slist_push_pop() {
    let bytes: [u8; 8] = kani::any();
    let head = Head::of(bytes);
    assert!(head.bytes() == bytes);
    let entry = Va::new(kani::any());
    match head.pushed(entry) {
        Some(pushed) => {
            assert!(pushed.first == entry && u32::from(pushed.depth) == u32::from(head.depth) + 1);
            assert!(pushed.popped(head.first) == Some(head));
        }
        None => assert_eq!(head.depth, u16::MAX),
    }
    assert_eq!(head.popped(entry).is_none(), head.depth == 0);
    let flushed = head.flushed();
    assert!(flushed.first.get() == 0 && flushed.depth == 0 && flushed.count == head.count);
}
