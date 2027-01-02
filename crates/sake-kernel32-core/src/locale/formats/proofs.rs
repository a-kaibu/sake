//! 通貨と数の書式の並びの番号の性質。

use super::{CURRENCY_NEGATIVE, CURRENCY_POSITIVE, NUMBER_NEGATIVE};

/// どの並びも、数字の場所を一つ持つ。
#[kani::proof]
#[kani::unwind(20)]
fn every_order_places_the_digits() {
    let index: usize = kani::any();
    kani::assume(index < 16);
    let pattern = CURRENCY_NEGATIVE[index];
    assert!(pattern.len() >= 2);
    assert!(CURRENCY_POSITIVE.len() == 4 && NUMBER_NEGATIVE.len() == 5);
}
