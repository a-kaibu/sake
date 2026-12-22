//! user32 の座標計算。入力の端と、96 DPI の Windows で測った枠の大きさを確かめる。

use super::{Point, Rect, desktop, frame, monitors, rects};
use crate::run::Screen;

/// 既定の画面の長方形。
const SCREEN: Rect = desktop::desktop_rect(Screen::Xga);

const COORDS: [i32; 5] = [i32::MIN, -1, 0, 1, i32::MAX];

/// # 契約
/// - 後: 各軸に i32 の両端・-1・0・1 を取る 25 点を一度ずつ返す
fn points() -> impl Iterator<Item = Point> {
    COORDS.into_iter().flat_map(|x| COORDS.into_iter().map(move |y| Point { x, y }))
}

/// # 契約
/// - 後: 25 点から独立に選んだ対角二点を、順序と逆転を保って一度ずつ返す
fn rectangles() -> impl Iterator<Item = Rect> {
    points().flat_map(|a| points().map(move |b| Rect { left: a.x, top: a.y, right: b.x, bottom: b.y }))
}

/// i64 上で正確な和を求め、下位の 4 バイトを読む。
/// # 契約
/// - 前: 加減算は i64 に収まる
/// - 後: 座標に変位を加えた結果の下位 32 ビットを符号付きで読む
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i32, i64) -> i32)]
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
    for rect in rectangles() {
        let Rect { left, top, right, bottom } = rect;
        let width = left.abs_diff(left.max(right));
        let height = top.abs_diff(top.max(bottom));
        assert_eq!(rect.size(), (width, height));
        for pt in points() {
            let x = i64::from(pt.x).saturating_sub(i64::from(left));
            let y = i64::from(pt.y).saturating_sub(i64::from(top));
            assert_eq!(rect.contains(pt.x, pt.y), (0..i64::from(width)).contains(&x) && (0..i64::from(height)).contains(&y));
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

#[test]
fn exhaustive_rect_displacements() {
    for Rect { left, top, right, bottom } in rectangles() {
        let edges = [left, top, right, bottom];
        for Point { x, y } in points() {
            let (dx, dy) = (i64::from(x), i64::from(y));
            let (r, b) = (shifted(right, dx), shifted(bottom, dy));
            assert_eq!(rects::offset(edges, x, y), [shifted(left, dx), shifted(top, dy), r, b]);
            assert_eq!(rects::inflate(edges, x, y), [shifted(left, dx.saturating_neg()), shifted(top, dy.saturating_neg()), r, b]);
        }
    }
}

/// 題名つきと枠なしの WM_NCCALCSIZE。折り返した後の座標で逆転を調べる。
#[test]
fn exhaustive_client_edges() {
    for rect in rectangles() {
        for (border, upper) in [(0, 0), (8, 31)] {
            let insets = frame::Insets { border, top: upper, edge: 0 };
            let left = shifted(rect.left, i64::from(border));
            let top = shifted(rect.top, i64::from(upper));
            let right = shifted(rect.right, i64::from(border).saturating_neg()).max(left);
            let bottom = shifted(rect.bottom, i64::from(border).saturating_neg()).max(top);
            assert_eq!(insets.client(rect), Rect { left, top, right, bottom });
        }
    }
}

/// 画面の各軸を整数の画素列として走査し、実際に残る最初と最後の画素を調べる。
#[test]
fn exhaustive_monitor_edges() {
    let coords = |end: i32| [i32::MIN, -1, 0, 1, end.saturating_sub(1), end, end.saturating_add(1), i32::MAX];
    let corners = || coords(1024).into_iter().flat_map(|x| coords(768).into_iter().map(move |y| Point { x, y }));
    let pixels = |lo, hi, limit: i32| {
        let mut hits = (0..limit).filter(|p| (lo..hi).contains(p));
        let first = hits.next()?;
        Some((first, hits.next_back().unwrap_or(first).saturating_add(1)))
    };
    for a in corners() {
        let inside = (0..1024).contains(&a.x) && (0..768).contains(&a.y);
        assert_eq!(SCREEN.contains(a.x, a.y), inside);
        for b in corners() {
            let rect = Rect { left: a.x, top: a.y, right: b.x, bottom: b.y };
            let overlap = pixels(a.x, b.x, 1024).zip(pixels(a.y, b.y, 768));
            let expected = overlap.map(|((left, right), (top, bottom))| Rect { left, top, right, bottom });
            assert_eq!(monitors::clipped(SCREEN, rect), expected, "{rect:?}");
            let found = if a.x < b.x && a.y < b.y { expected.is_some() } else { inside };
            assert_eq!(monitors::on_screen(SCREEN, rect), found, "{rect:?}");
        }
    }
}

/// 各辺の値は -1..=2。3×3 の各単位正方形を 1 ビットで表す。
/// # 契約
/// - 前: 各辺は -1..=2
/// - 後: 矩形に含まれる単位正方形の集合を返す
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn([i32; 4]) -> u16)]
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
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u16) -> [i32; 4])]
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
    adjust_window_styles(frame::FrameEra::Padded, 8);
}

/// 求める Windows の版が 6.0 より古い実行ファイル (guest/framever400.golden) では、WS_CAPTION だけの枠が 3 になる。
#[test]
fn exhaustive_adjust_window_styles_before_six() {
    adjust_window_styles(frame::FrameEra::Thin, 3);
}

/// `era` での全ての様式の枠を、WS_CAPTION だけの枠の幅を `captioned` として確かめる。
///
/// # 契約
/// - 後: 全ての様式の枠が Windows 実機で測った幅
///
/// 篩型で絞らない: 幅はどの値でも (比べるだけ)
#[flux_rs::spec(fn(frame::FrameEra, i64))]
fn adjust_window_styles(era: frame::FrameEra, captioned: i64) {
    let frames: [(u32, i64); 8] = [(0, 0), (0x40, 3), (0x80, 1), (0xc0, captioned), (4, 7), (0x44, 8), (0x84, 8), (0xc4, 8)];
    let rects = [
        Rect { left: 0, top: 0, right: 30, bottom: 100 },
        Rect { left: i32::MIN, top: i32::MIN, right: i32::MAX, bottom: i32::MAX },
        Rect { left: -2_147_483_646, top: -2_147_483_618, right: 2_147_483_640, bottom: 2_147_483_645 },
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
                    let insets = frame::insets("AdjustWindowRectEx", era, style, extra, menu).expect("測った様式");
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
