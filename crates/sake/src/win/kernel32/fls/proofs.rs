//! FLS の番号の確かめ方 (`Index::of`)、次の番号 (`next_index`) の性質。スレッドの欄の値の置き方、スレッドごとの欄の有無、後始末の関数を呼ぶ順、最後のエラーと Windows 実機との照合は guest/fls.c・
//! guest/flsorder.c・guest/flsexit.c の縦断試験。

use super::{Index, LIMIT, next_index};

/// 範囲: Index::of の全 u32 と next_index の 0..4079 の全ての最大番号。範囲・0 の拒否・次の番号と尽き方。
#[kani::proof]
#[kani::unwind(1)]
fn fls_index_rules() {
    let raw: u32 = kani::any();
    match Index::of("FlsGetValue", raw) {
        Err(_) => assert_eq!(raw, 0),
        Ok(None) => assert!(raw >= LIMIT),
        Ok(Some(index)) => {
            assert!(raw >= 1 && raw < LIMIT);
            assert_eq!(index.0, raw);
        }
    }
    let top: u32 = kani::any();
    kani::assume(top < LIMIT);
    match next_index(top) {
        Some(index) => {
            assert_eq!(index.0, top + 1);
            assert!(index.0 >= 1 && index.0 < LIMIT);
        }
        None => assert_eq!(top, LIMIT - 1),
    }
}
