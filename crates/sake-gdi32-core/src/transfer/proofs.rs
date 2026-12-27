use sake_geom::{Point, Rect};

use super::{Cut, Reach, buffer_row, scan_lines};

/// SetDIBitsToDevice の写す走査線はどれも画像の範囲とバッファの範囲に入り、バッファの行は範囲の中で走査線ごとに違う。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_scan_lines() {
    let (ys, height, start, lines): (u32, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    let buffer = Cut { from: start, len: lines };
    let scan = scan_lines(Cut { from: ys, len: height }, buffer);
    assert!(scan.answer <= lines);
    let (one, other): (u32, u32) = (kani::any(), kani::any());
    let flipped: bool = kani::any();
    let inside = |line: u32| scan.first <= line && line < scan.end;
    if inside(one) {
        assert!(one >= ys && one - ys < height);
        let Some(row) = buffer_row(one, buffer, flipped) else { panic!("写す走査線がバッファに無い") };
        assert!(row < lines);
        if inside(other) && one < other {
            let Some(next) = buffer_row(other, buffer, flipped) else { panic!("写す走査線がバッファに無い") };
            assert_eq!(if flipped { row.checked_sub(next) } else { next.checked_sub(row) }, Some(other - one));
        }
    }
}

/// BitBlt が描く矩形は、転送先の矩形の点のうち、ずらした先が転送元の範囲にある点だけを全て含む。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_blit_within_source() {
    let value = || {
        let value: i64 = kani::any();
        kani::assume(value > -(1 << 34) && value < 1 << 34);
        value
    };
    let area = Rect { left: value(), top: value(), right: value(), bottom: value() };
    let bounds = Rect { left: value(), top: value(), right: value(), bottom: value() };
    let (dx, dy, x, y) = (value(), value(), value(), value());
    let inside = |rect: Rect<i64>, x: i64, y: i64| rect.left <= x && x < rect.right && rect.top <= y && y < rect.bottom;
    let drawn = Reach { area, bounds }.within(Point { x: dx, y: dy });
    assert_eq!(inside(drawn, x, y), inside(area, x, y) && inside(bounds, x + dx, y + dy));
}
