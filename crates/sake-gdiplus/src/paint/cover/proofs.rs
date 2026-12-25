//! 塗る画素を範囲で切る規則の、全ての値についての性質。

use super::Strip;

/// 範囲で切ると、範囲の中の標本の数はそのまま、外は 0 で、始めの画素も画素の数も変わらない。
#[kani::proof]
#[kani::unwind(4)]
fn gdiplus_clipped_strips() {
    let (first, counts): (u32, [u32; 3]) = (kani::any(), kani::any());
    kani::assume(first <= u32::MAX - 3);
    let (from, to): (u32, u32) = (kani::any(), kani::any());
    let strip = Strip { first, counts: counts.to_vec() }.trimmed(&(from..to));
    assert!(strip.first == first && strip.counts.len() == 3);
    let at: usize = kani::any();
    kani::assume(at < 3);
    let place = u64::from(first) + at as u64;
    let kept = u64::from(from) <= place && place < u64::from(to);
    assert!(strip.counts[at] == if kept { counts[at] } else { 0 });
}
