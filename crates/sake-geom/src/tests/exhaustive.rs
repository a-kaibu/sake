//! 小さい座標の全ての組の性質。

use super::*;

const COORDS: [i32; 5] = [i32::MIN, -1, 0, 1, i32::MAX];

/// 各軸に i32 の両端・-1・0・1 を取る 25 点を一度ずつ返す。
fn points() -> impl Iterator<Item = Point<i32>> {
    COORDS.into_iter().flat_map(|x| COORDS.into_iter().map(move |y| Point { x, y }))
}

/// 25 点から独立に選んだ対角二点を、順序と逆転を保って一度ずつ返す。
fn rectangles() -> impl Iterator<Item = Rect<i32>> {
    points().flat_map(|a| points().map(move |b| Rect { left: a.x, top: a.y, right: b.x, bottom: b.y }))
}

/// i64 上で正確な和を求め、下位の 4 バイトを読む。
pub(super) fn shifted(value: i32, delta: i64) -> i32 {
    let [a, b, c, d, ..] = i64::from(value).saturating_add(delta).to_le_bytes();
    i32::from_le_bytes([a, b, c, d])
}

#[test]
fn exhaustive_client_coordinates() {
    for origin in points() {
        let client = Rect { left: origin.x, top: origin.y, ..Rect::default() };
        let (dx, dy) = (i64::from(origin.x), i64::from(origin.y));
        for pt in points() {
            let screen = client.to_screen(pt);
            assert_eq!(screen, Point { x: shifted(pt.x, dx), y: shifted(pt.y, dy) });
            assert_eq!(client.to_client(pt), Point { x: shifted(pt.x, dx.saturating_neg()), y: shifted(pt.y, dy.saturating_neg()) });
            assert_eq!(client.to_client(screen), pt);
        }
    }
}

#[test]
fn exhaustive_rect_geometry() {
    for rect in rectangles() {
        let Rect { left, top, right, bottom } = rect;
        let width = left.abs_diff(left.max(right));
        let height = top.abs_diff(top.max(bottom));
        assert_eq!(rect.size(), Size { width, height });
        for pt in points() {
            let x = i64::from(pt.x).saturating_sub(i64::from(left));
            let y = i64::from(pt.y).saturating_sub(i64::from(top));
            assert_eq!(rect.contains(pt), (0..i64::from(width)).contains(&x) && (0..i64::from(height)).contains(&y));
        }
    }
}

/// 各バイト位置に 0 から 255 を一つずつ立て、同じ位置へ戻るだけでなく各辺の値も確認する。
#[test]
fn exhaustive_rect_byte_positions() {
    for index in 0usize..16 {
        for byte in 0..=u8::MAX {
            let mut bytes = [0u8; 16];
            bytes[index] = byte;
            let mut words = [0i32; 4];
            let shift = u32::try_from(index % 4).unwrap().wrapping_mul(8);
            words[index / 4] = i32::from(byte).wrapping_shl(shift);
            let [left, top, right, bottom] = words;
            let rect = Rect { left, top, right, bottom };
            assert_eq!(Rect::from_bytes(bytes), rect);
            assert_eq!(rect.bytes(), bytes);
        }
    }
}
