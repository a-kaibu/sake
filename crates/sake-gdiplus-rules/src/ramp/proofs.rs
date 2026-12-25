//! 線のグラデーションの整数の計算の、全ての値についての性質。

use super::{packed, stepped};

/// 0 から 255 の成分はそのまま詰まり、青と緑の下の 16 ビットは、どの値でも他の成分に変えられない。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_ramp_lanes() {
    let parts: [u32; 4] = kani::any();
    let [blue, green, red, alpha] = packed(parts);
    assert!(u32::from(blue) == parts[0] & 0xffff && u32::from(green) == parts[1] & 0xffff);
    assert!(u32::from(red) == (parts[2] | parts[0] >> 16) & 0xffff);
    assert!(u32::from(alpha) == (parts[3] | parts[1] >> 16) & 0xffff);
}

/// 混ぜた色は二つの色の間にあり、重み 0 では始めの色のまま。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_ramp_steps() {
    let (from, to, weight): ([u8; 4], [u8; 4], u8) = (kani::any(), kani::any(), kani::any());
    let wide = |[a, b, c, d]: [u8; 4]| [u16::from(a), u16::from(b), u16::from(c), u16::from(d)];
    let mixed = stepped((wide(from), wide(to)), weight).to_le_bytes();
    let at: usize = kani::any();
    kani::assume(at < 4);
    assert!(from[at].min(to[at]) <= mixed[at] && mixed[at] <= from[at].max(to[at]));
    assert!(weight != 0 || mixed[at] == from[at]);
}
