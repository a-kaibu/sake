//! 装置の数の性質。

/// 装置の数を尋ねたのが初めてかは、数えてもおらず装置を開いてもいないときだけ真で、尋ねた後は偽。
#[kani::proof]
#[kani::unwind(1)]
fn winmm_first_count() {
    let (mut counted, next): (bool, u32) = (kani::any(), kani::any());
    let before = counted;
    assert_eq!(super::first_count(&mut counted, next), !before && next == 0);
    assert!(counted);
    assert!(!super::first_count(&mut counted, next));
}
