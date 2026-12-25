//! スレッド環境 (TEB) の最後のエラーコードの欄の場所の性質。値の読み書きは guest/netaddr.c の縦断試験。

use super::last_error_at;
use crate::guest::Va;
use crate::win::{TEB_EXCEPTION_LIST, TEB_PEB, TEB_PROCESS_ID, TEB_SELF, TEB_STACK_BASE, TEB_STACK_LIMIT, TEB_THREAD_ID, TEB_TLS_POINTER};

/// 任意の番地のスレッド環境で、最後のエラーコードの欄は 0x34 にあり、sake の書く他の 4 バイトの欄のどれとも重ならない。
#[kani::proof]
#[kani::unwind(9)]
fn teb_last_error_field() {
    let teb: u32 = kani::any();
    let place = last_error_at(Va::new(teb)).get();
    assert_eq!(place, teb.wrapping_add(0x34));
    let offset = place.wrapping_sub(teb);
    for field in [TEB_EXCEPTION_LIST, TEB_STACK_BASE, TEB_STACK_LIMIT, TEB_SELF, TEB_PROCESS_ID, TEB_THREAD_ID, TEB_TLS_POINTER, TEB_PEB] {
        assert!(offset + 4 <= field || field + 4 <= offset);
    }
}
