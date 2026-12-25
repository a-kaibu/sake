//! 要素の順の進み方の性質。Windows 実機との照合は guest/saown.c の縦断試験。

use super::{Array, Elements, Job};
use sake_oleaut32_core::layout::Owned;

/// 任意の配列と範囲で、三つまで進めても、要素は範囲の中に収まり、元の番地も同じだけ進む。残りは一つずつ減り、0 で終わる。
#[kani::proof]
#[kani::unwind(4)]
fn safearray_elements_stay_inside() {
    let element = if kani::any() { 4 } else { 16 };
    let (from, to, source): (u32, u32, u32) = kani::any();
    let array = Array { at: kani::any(), dims: kani::any(), features: kani::any(), element, locks: kani::any(), data: kani::any() };
    let mut left = Elements::new(Owned::Variant, array, from, to, Job::Replace { from: source });
    for index in 0..3u32 {
        let Some(rest) = left.rest() else {
            assert_eq!(left.left, 0);
            return;
        };
        let offset = left.at.wrapping_sub(array.data);
        assert_eq!(offset, from.wrapping_add(index * element));
        assert!(u64::from(from) + u64::from(index + 1) * u64::from(element) <= u64::from(to));
        assert_eq!(left.job, Job::Replace { from: source.wrapping_add(index * element) });
        assert_eq!(rest.left, left.left - 1);
        left = rest;
    }
}
