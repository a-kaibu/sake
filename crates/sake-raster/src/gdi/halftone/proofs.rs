use super::{QUANTUM, centre, doubled};

/// 伸びる軸が写す元の位置は、元の中。
#[kani::proof]
fn expanding_centres_stay_in_the_source() {
    let (source, to, o): (u8, u8, u8) = (kani::any(), kani::any(), kani::any());
    kani::assume(source >= 1 && source <= to && o < to);
    assert!(centre(usize::from(o), usize::from(source), usize::from(to)) < usize::from(source));
}

/// ちょうど 2 倍の線形補間は、元の中の二つに和が 8192 の重みを置く。
#[kani::proof]
#[kani::unwind(3)]
fn doubled_weights_sum_to_the_quantum() {
    let (source, i): (u8, u8) = (kani::any(), kani::any());
    kani::assume(source >= 1 && source <= 32 && u16::from(i) < u16::from(source) * 2);
    let taps = doubled(usize::from(i), usize::from(source), usize::from(source) * 2);
    assert!(taps.len() == 2);
    for &(at, weight) in &taps {
        assert!(at < usize::from(source) && weight >= 0 && weight <= QUANTUM);
    }
    assert!(taps.iter().map(|&(_, w)| w).sum::<i64>() == QUANTUM);
}
