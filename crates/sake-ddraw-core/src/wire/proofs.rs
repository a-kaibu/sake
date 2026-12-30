//! ゲストと受け渡す構造体の証明。

use super::Caps2;

/// 付いている面の照合: 任意の性質の二つの組で、当たるのは、求めたビットが一つはあり、その全てを面が持つときだけ。
#[kani::proof]
#[kani::unwind(33)]
fn ddraw_attachments_hold_every_asked_bit() {
    let has: [u32; 4] = kani::any();
    let asked: [u32; 4] = kani::any();
    let of = |[caps, caps2, caps3, caps4]: [u32; 4]| Caps2 { caps, caps2, caps3, caps4 };
    let answer = of(has).answers(of(asked));
    let (word, bit): (usize, u32) = (kani::any(), kani::any());
    kani::assume(word < 4 && bit < 32);
    let (wants, holds) = (asked[word] >> bit & 1 == 1, has[word] >> bit & 1 == 1);
    // 求めたのに無いビットが一つでもあれば当たらない。
    assert!(!(answer && wants && !holds));
    assert!(!(answer && asked == [0; 4]));
    if !answer && asked != [0; 4] {
        assert!((0..4).any(|at| asked[at] & !has[at] != 0));
    }
}
