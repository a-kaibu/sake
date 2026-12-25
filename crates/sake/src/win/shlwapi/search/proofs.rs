//! 配列の位置の規則 (`place`) の、任意の数と番号についての性質。Windows 実機との照合は guest/shlmisc.c の縦断試験。

use super::place;

/// 数の内の番号だけが位置を持ち、4 倍であふれない。数の外の番号が必ず来るので、引く繰り返しは終わる。
#[kani::proof]
#[kani::unwind(1)]
fn search_places() {
    let count: i32 = kani::any();
    let index: u32 = kani::any();
    let inside = i64::from(index) < i64::from(count);
    match place(count, index) {
        Some(place) => assert!(inside && (index >= 0x4000_0000 || u64::from(place) == u64::from(index) * 4)),
        None => assert!(!inside),
    }
}
