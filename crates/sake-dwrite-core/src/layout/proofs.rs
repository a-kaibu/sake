//! レイアウトの持つ参照の証明。

use crate::layout::grips::{Grip, gained};

/// 任意の二つずつの参照の並びで、得たものは、どの参照についても、後の数が前の数を超えた分だけある。
#[kani::proof]
#[kani::unwind(5)]
fn dwrite_layout_grips() {
    let grip = || if kani::any() { Grip::Collection(kani::any()) } else { Grip::Guest(kani::any()) };
    let (before, after) = ([grip(), grip()], [grip(), grip()]);
    let known = grip();
    let left = gained(&before, &after);
    let count = |grips: &[Grip]| grips.iter().filter(|grip| **grip == known).count();
    assert_eq!(count(&left), count(&after).saturating_sub(count(&before)));
}
