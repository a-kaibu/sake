//! メソッドを呼ぶだけの関数の、引数の見方の性質。Windows 実機との照合は guest/wicproxy.c。

use super::drawable;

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
