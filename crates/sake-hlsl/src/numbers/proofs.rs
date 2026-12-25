//! 長さと番号を狭める変換の Kani の証明。

use crate::numbers::{short, small};

/// どの長さでも、収まれば同じ値で、他は一番大きい値。
#[kani::proof]
#[kani::unwind(1)]
fn narrow_numbers() {
    let at: usize = kani::any();
    assert!(u32::try_from(at).map_or(short(at) == u32::MAX, |same| short(at) == same));
    assert!(u8::try_from(at).map_or(small(at) == u8::MAX, |same| small(at) == same));
}
