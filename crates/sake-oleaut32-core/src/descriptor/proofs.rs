//! 要素の順の進み方の性質。Windows 実機との照合は guest/saown.c の縦断試験。

use super::{Data, Elements, Job};
use crate::layout::Owned;

/// 任意のデータと範囲で、三つまで進めても、要素は範囲の中に収まり、元の番地も同じだけ進む。残りは一つずつ減り、0 で終わる。
#[kani::proof]
#[kani::unwind(4)]
fn safearray_elements_stay_inside() {
    let element = if kani::any() { 4 } else { 16 };
    let (from, to, source, at): (u32, u32, u32, u32) = kani::any();
    let mut left = Elements::new(Owned::Variant, Data { at, element }, from..to, Job::Replace { from: source });
    for index in 0..3u32 {
        let Some((found, rest)) = left.step() else {
            assert_eq!(left.left, 0);
            return;
        };
        let offset = found.at.wrapping_sub(at);
        assert_eq!(offset, from.wrapping_add(index * element));
        assert!(u64::from(from) + u64::from(index + 1) * u64::from(element) <= u64::from(to));
        assert_eq!(found.job, Job::Replace { from: source.wrapping_add(index * element) });
        assert_eq!(rest.left, left.left - 1);
        left = rest;
    }
}
