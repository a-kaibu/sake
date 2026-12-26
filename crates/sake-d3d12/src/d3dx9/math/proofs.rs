//! 重なりの見分けの証明。答えのビットは範囲外 (guest/dxmath.golden と guest/dxnear.golden)。

use sake::guest::{Extent, overlaps};

/// 範囲の重なりは、両方に入る番地が在ることと同じ。
#[kani::proof]
#[kani::unwind(1)]
fn guest_ranges_overlap() {
    let (a, b): (u32, u32) = (kani::any(), kani::any());
    let (a_len, b_len): (u32, u32) = (kani::any(), kani::any());
    let within = |at: u64, start: u32, len: u32| u64::from(start) <= at && at < u64::from(start) + u64::from(len);
    let overlapped = overlaps(Extent { at: a, len: a_len as usize }, Extent { at: b, len: b_len as usize });
    let at: u64 = kani::any();
    assert!(overlapped || !(within(at, a, a_len) && within(at, b, b_len)));
    let later = u64::from(a.max(b));
    assert_eq!(overlapped, within(later, a, a_len) && within(later, b, b_len));
}
