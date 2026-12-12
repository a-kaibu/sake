//! user32 の座標計算。入力の端と、96 DPI の Windows で測った枠の大きさを確かめる。

use super::{Point, Rect, frame, rects};

const COORDS: [i32; 5] = [i32::MIN, -1, 0, 1, i32::MAX];

/// # 契約
/// - 前: なし
/// - 後: 各軸に i32 の両端・-1・0・1 を取る 25 点を一度ずつ返す
fn points() -> impl Iterator<Item = Point> {
    COORDS.into_iter().flat_map(|x| COORDS.into_iter().map(move |y| Point { x, y }))
}

/// i64 上で正確な和を求め、下位の 4 バイトを読む。
/// # 契約
/// - 前: 加減算は i64 に収まる
/// - 後: 座標に変位を加えた結果の下位 32 ビットを符号付きで読む
fn shifted(value: i32, delta: i64) -> i32 {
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
    for Point { x: left, y: top } in points() {
        for Point { x: right, y: bottom } in points() {
            let rect = Rect { left, top, right, bottom };
            let width = left.abs_diff(left.max(right));
            let height = top.abs_diff(top.max(bottom));
            assert_eq!(rect.size(), (width, height));
            for pt in points() {
                let x = i64::from(pt.x).saturating_sub(i64::from(left));
                let y = i64::from(pt.y).saturating_sub(i64::from(top));
                assert_eq!(rect.contains(pt), (0..i64::from(width)).contains(&x) && (0..i64::from(height)).contains(&y));
            }
        }
    }
}

/// 各辺の値は -1..=2。3×3 の各単位正方形を 1 ビットで表す。
/// # 契約
/// - 前: 各辺は -1..=2
/// - 後: 矩形に含まれる単位正方形の集合を返す
fn cells([left, top, right, bottom]: [i32; 4]) -> u16 {
    let mut mask = 0u16;
    for y in -1..2 {
        for x in -1..2 {
            mask <<= 1;
            if (left..right).contains(&x) && (top..bottom).contains(&y) {
                mask |= 1;
            }
        }
    }
    mask
}

/// 末尾のビットが右下。残った点だけを囲む最小の矩形を求める。
/// # 契約
/// - 前: 下位 9 ビットが 3×3 の単位正方形を表す
/// - 後: 点集合を囲む最小矩形、空なら全辺 0
fn bounds(mut mask: u16) -> [i32; 4] {
    if mask == 0 {
        return [0; 4];
    }
    let (mut l, mut t, mut r, mut b) = (2, 2, -1, -1);
    for y in (-1i32..2).rev() {
        for x in (-1i32..2).rev() {
            if mask & 1 != 0 {
                l = l.min(x);
                t = t.min(y);
                r = r.max(x.saturating_add(1));
                b = b.max(y.saturating_add(1));
            }
            mask >>= 1;
        }
    }
    [l, t, r, b]
}

#[test]
fn exhaustive_rect_sets() {
    let rect = |n: u8| [n, n >> 2, n >> 4, n >> 6].map(|v| i32::from(v & 3).saturating_sub(1));
    for a in (0..=u8::MAX).map(rect) {
        let first = cells(a);
        assert_eq!(rects::empty(a), first == 0);
        for b in (0..=u8::MAX).map(rect) {
            let second = cells(b);
            assert_eq!(rects::union(a, b), bounds(first | second), "union {a:?} {b:?}");
            assert_eq!(rects::intersection(a, b), bounds(first & second), "intersection {a:?} {b:?}");
            // SubtractRect は初めから空だった第 1 入力の座標をそのまま残す。
            let expected = if first == 0 { a } else { bounds(first & !second) };
            assert_eq!(rects::difference(a, b), expected, "difference {a:?} {b:?}");
        }
    }
}

/// Windows 実機で WS_BORDER、WS_DLGFRAME、WS_THICKFRAME の全組を測った値。
/// ほかの様式 7 ビット、拡張 2 ビットも独立に変える。
#[test]
fn exhaustive_adjust_window_styles() {
    let frames: [(u32, i64); 8] = [(0, 0), (0x40, 3), (0x80, 1), (0xc0, 8), (4, 7), (0x44, 8), (0x84, 8), (0xc4, 8)];
    let rects = [
        Rect { left: 0, top: 0, right: 30, bottom: 100 },
        Rect { left: i32::MIN, top: i32::MIN, right: i32::MAX, bottom: i32::MAX },
        Rect { left: -2147483646, top: -2147483618, right: 2147483640, bottom: 2147483645 },
        Rect { left: i32::MAX, top: i32::MAX, right: i32::MIN, bottom: i32::MIN },
    ];
    for (flags, width) in frames {
        let mut rest = 0x960b_0000u32;
        loop {
            let style = rest | (flags << 16);
            for (extra, edge) in [(0, 0), (0x100, 0), (0x200, 2), (0x300, 2)] {
                for menu in [false, true] {
                    let border = width.saturating_add(edge);
                    let top = border.saturating_add(if flags >= 0xc0 { 23 } else { 0 }).saturating_add(if menu { 20 } else { 0 });
                    let insets = frame::insets("AdjustWindowRectEx", style, extra, menu).expect("測った様式");
                    for rect in rects {
                        let expected = Rect {
                            left: shifted(rect.left, border.saturating_neg()),
                            top: shifted(rect.top, top.saturating_neg()),
                            right: shifted(rect.right, border),
                            bottom: shifted(rect.bottom, border),
                        };
                        assert_eq!(insets.window(rect), expected, "style={style:#x} ex={extra:#x} menu={menu}");
                    }
                }
            }
            if rest == 0 {
                break;
            }
            rest = rest.wrapping_sub(1) & 0x960b_0000;
        }
    }
}
