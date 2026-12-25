//! 面の画素の並びの性質。

use super::Order;

/// 広がった面は、前の行の並びの画素を同じ位置に保ち、他を 0 にする。2×2 の前の面から、縮む・広がる・行の足りない四つの面への全ての画素。
#[kani::proof]
#[kani::unwind(38)]
fn shown_relaid_rows() {
    let old: [u8; 16] = kani::any();
    for (before, width, height) in [(2, 3, 3), (2, 1, 2), (1, 2, 3), (2, 2, 1)] {
        let new = super::relaid(&old, before, width, height);
        assert_eq!(new.len(), width * height * 4);
        for (at, byte) in new.iter().enumerate() {
            let (row, column) = (at / (width * 4), at % (width * 4));
            let source = row * before * 4 + column;
            let expected = if column < before * 4 && source < old.len() { old[source] } else { 0 };
            assert_eq!(*byte, expected);
        }
    }
}

/// 赤・緑・青の並びも青・緑・赤の並びも、同じ色の青・緑・赤・0 になる。
#[kani::proof]
#[kani::unwind(5)]
fn shown_pixels() {
    let [red, green, blue, clear]: [u8; 4] = kani::any();
    let window = [blue, green, red, 0];
    assert_eq!(Order::Rgba.shown([red, green, blue, clear]), window);
    assert_eq!(Order::Bgra.shown([blue, green, red, clear]), window);
}
