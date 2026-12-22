//! 広がった面の画素の並びと、画面の外の枠の判定の性質。

/// 広がった面は、前の行の並びの画素を同じ位置に保ち、他を 0 にする。2×2 の前の面から、縮む・広がる・行の足りない四つの面への全ての画素。
#[kani::proof]
#[kani::unwind(38)]
fn user_relaid_rows() {
    let old: [u8; 16] = kani::any();
    for (before, width, height) in [(2, 3, 3), (2, 1, 2), (1, 2, 3), (2, 2, 1)] {
        let new = crate::win::user32::grow::relaid(&old, before, width, height);
        assert_eq!(new.len(), width * height * 4);
        for (at, byte) in new.iter().enumerate() {
            let (row, column) = (at / (width * 4), at % (width * 4));
            let source = row * before * 4 + column;
            let expected = if column < before * 4 && source < old.len() { old[source] } else { 0 };
            assert_eq!(*byte, expected);
        }
    }
}

/// 枠が画面に見えないなら枠の点は一つも画面に無く、見えるなら枠と画面の両方に入る点がある。画面の近くの任意の長方形と点。
#[kani::proof]
#[kani::unwind(5)]
fn user_frame_outside() {
    use crate::win::user32::Rect;
    let near = || {
        let rect = Rect { left: kani::any(), top: kani::any(), right: kani::any(), bottom: kani::any() };
        kani::assume((-4096..=4096).contains(&rect.left) && (-4096..=4096).contains(&rect.top));
        kani::assume((rect.left..=4096).contains(&rect.right) && (rect.top..=4096).contains(&rect.bottom));
        rect
    };
    let (outer, client) = (near(), near());
    let screen = Rect { left: 0, top: 0, right: 1280, bottom: 720 };
    let holds = |rect: Rect, (x, y): (i32, i32)| rect.left <= x && x < rect.right && rect.top <= y && y < rect.bottom;
    let framed = |point| holds(outer, point) && holds(screen, point) && !holds(client, point);
    let point: (i32, i32) = kani::any();
    if super::frame_outside(outer, client, screen) {
        assert!(!framed(point));
    } else {
        // 見える枠の角のどれかが、枠と画面の両方に入る。
        let (left, top) = (outer.left.max(0), outer.top.max(0));
        let (right, bottom) = (outer.right.min(1280) - 1, outer.bottom.min(720) - 1);
        assert!(framed((left, top)) || framed((right, top)) || framed((left, bottom)) || framed((right, bottom)));
    }
}
