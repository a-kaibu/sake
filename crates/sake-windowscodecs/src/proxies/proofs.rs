//! メソッドを呼ぶだけの関数の、引数の見方の性質。Windows 実機との照合は guest/wicproxy.c。

use super::{FINEST, drawable, fine, supplied};

/// 全ての三つの引数と印で: 通るのは、印の付いた引数が全て 0 でないときだけ。
#[kani::proof]
#[kani::unwind(4)]
fn wic_proxies_need_their_arguments() {
    let args: [u32; 3] = kani::any();
    let needed: u32 = kani::any();
    let [a, b, c] = args;
    let passes = (needed & 1 == 0 || a != 0) && (needed & 2 == 0 || b != 0) && (needed & 4 == 0 || c != 0);
    assert_eq!(supplied(&args, needed), passes);
}

/// 全ての矩形で: 左上が負なら断り、他は幅と高さが正のときだけ画素がある。
#[kani::proof]
#[kani::unwind(1)]
fn wic_rectangles_start_inside() {
    let rect: [i32; 4] = kani::any();
    let [x, y, width, height] = rect;
    match drawable(rect) {
        None => assert!(x < 0 || y < 0),
        Some(some) => assert!(x >= 0 && y >= 0 && some == (width >= 1 && height >= 1)),
    }
}

/// 全ての数で: 通るのは FINEST 以上の数だけで、0・負の数・非数は通らない。
#[kani::proof]
#[kani::unwind(1)]
fn wic_resolutions_are_positive() {
    let (low, high): (u32, u32) = kani::any();
    let value = f64::from_bits(u64::from(high) << 32 | u64::from(low));
    if fine(low, high) {
        assert!(value.is_sign_positive() && !value.is_nan() && value >= FINEST);
    } else {
        assert!(value.is_nan() || value < FINEST);
    }
}
