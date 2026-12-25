use super::{QUANTUM, axis};

/// 縮む軸の重みは、出力の位置ごとに和が 8192。
#[kani::proof]
#[kani::unwind(6)]
fn axis_weights_sum_to_the_quantum() {
    let source: u8 = kani::any();
    let to: u8 = kani::any();
    kani::assume(source >= 1 && source <= 4 && to >= 1 && to <= 4);
    let rows = axis(usize::from(source), usize::from(to));
    assert!(rows.iter().all(|taps| taps.iter().map(|&(_, w)| w).sum::<i64>() == QUANTUM));
}
