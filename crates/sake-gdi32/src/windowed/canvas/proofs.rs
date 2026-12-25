//! 広がった面の画素の並びの性質。

/// 広がった面は、前の行の並びの画素を同じ位置に保ち、他を 0 にする。2×2 の前の面から、縮む・広がる・行の足りない四つの面への全ての画素。
#[kani::proof]
#[kani::unwind(38)]
fn gdi_relaid_rows() {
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
