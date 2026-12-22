//! セマフォの数の検査。

use super::counts;

/// 始めの数と最大の数は、最大が正で始めがその中のときだけ受け取り、そのまま返す。
#[kani::proof]
#[kani::unwind(1)]
fn semaphore_counts() {
    let (initial, maximum): (u32, u32) = (kani::any(), kani::any());
    let taken = maximum >= 1 && maximum <= 0x7FFF_FFFF && initial <= maximum;
    assert_eq!(counts(initial, maximum), if taken { Some((initial, maximum)) } else { None });
}
