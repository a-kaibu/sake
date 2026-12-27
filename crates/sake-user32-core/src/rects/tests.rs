//! RECT の関数の性質。小さな矩形は含む画素を一つずつ数えて比べ、任意の矩形は proptest で確かめる。

use proptest::prelude::{ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, proptest};
use sake_geom::{Point, Rect};

use crate::corners::{points, rectangles, shifted};

use super::{at_origin, difference, empty, inflate, intersection, offset, union};

#[test]
fn exhaustive_rect_displacements() {
    for Rect { left, top, right, bottom } in rectangles() {
        let rect = Rect { left, top, right, bottom };
        for Point { x, y } in points() {
            let (dx, dy) = (i64::from(x), i64::from(y));
            let (r, b) = (shifted(right, dx), shifted(bottom, dy));
            assert_eq!(offset(rect, Point { x, y }), Rect { left: shifted(left, dx), top: shifted(top, dy), right: r, bottom: b });
            assert_eq!(inflate(rect, Point { x, y }), Rect { left: shifted(left, dx.saturating_neg()), top: shifted(top, dy.saturating_neg()), right: r, bottom: b });
        }
    }
}

/// 各辺の値は -1..=2。3×3 の各単位正方形を 1 ビットで表す。
fn cells(Rect { left, top, right, bottom }: Rect<i32>) -> u16 {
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
fn bounds(mut mask: u16) -> Rect<i32> {
    if mask == 0 {
        return Rect { left: 0, top: 0, right: 0, bottom: 0 };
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
    Rect { left: l, top: t, right: r, bottom: b }
}

#[test]
fn the_rect_sets_are_exact() {
    let rect = |n: u8| {
        let [left, top, right, bottom] = [n, n >> 2, n >> 4, n >> 6].map(|v| i32::from(v & 3).saturating_sub(1));
        Rect { left, top, right, bottom }
    };
    for a in (0..=u8::MAX).map(rect) {
        let first = cells(a);
        assert_eq!(empty(a), first == 0);
        for b in (0..=u8::MAX).map(rect) {
            let second = cells(b);
            assert_eq!(union(a, b), bounds(first | second), "union {a:?} {b:?}");
            assert_eq!(intersection(a, b), bounds(first & second), "intersection {a:?} {b:?}");
            // SubtractRect は初めから空だった第 1 入力の座標をそのまま残す。
            let expected = if first == 0 { a } else { bounds(first & !second) };
            assert_eq!(difference(a, b), expected, "difference {a:?} {b:?}");
        }
    }
}

fn rect() -> impl Strategy<Value = Rect<i32>> {
    (any::<i32>(), any::<i32>(), any::<i32>(), any::<i32>()).prop_map(|(left, top, right, bottom)| Rect { left, top, right, bottom })
}

/// `outer` が `inner` の全ての点を持つ (空の矩形は点が無い)。
fn holds(outer: Rect<i32>, inner: Rect<i32>) -> bool {
    empty(inner) || outer.left <= inner.left && outer.top <= inner.top && outer.right >= inner.right && outer.bottom >= inner.bottom
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 囲む矩形は二つを持ち、順に依らない。
    #[test]
    fn a_union_holds_both(a in rect(), b in rect()) {
        let both = union(a, b);
        prop_assert!(holds(both, a) && holds(both, b), "{both:?}");
        prop_assert_eq!(union(b, a), both);
    }

    /// 重なりは二つに持たれ、順に依らない。
    #[test]
    fn an_intersection_is_in_both(a in rect(), b in rect()) {
        let overlap = intersection(a, b);
        prop_assert!(holds(a, overlap) && holds(b, overlap), "{overlap:?}");
        prop_assert_eq!(intersection(b, a), overlap);
    }

    /// 引いた残りは初めの矩形の中で、重ならなければそのまま。
    #[test]
    fn a_difference_stays_in_the_first(a in rect(), b in rect()) {
        let rest = difference(a, b);
        prop_assert!(holds(a, rest) || empty(a), "{rest:?}");
        if empty(intersection(a, b)) {
            prop_assert_eq!(rest, a);
        }
    }

    /// 動かして戻せば同じ。
    #[test]
    fn an_offset_comes_back(a in rect(), x in any::<i32>(), y in any::<i32>()) {
        let back = Point { x: 0i32.wrapping_sub(x), y: 0i32.wrapping_sub(y) };
        prop_assert_eq!(offset(offset(a, Point { x, y }), back), a);
        prop_assert_eq!(inflate(inflate(a, Point { x, y }), back), a);
    }
}

proptest! {
    /// 原点にした長方形は、裏返っていても幅と高さが同じ。
    #[test]
    fn the_origin_keeps_the_extent(left in -100i32..100, top in -100i32..100, right in -100i32..100, bottom in -100i32..100) {
        let found = at_origin(Rect { left, top, right, bottom });
        prop_assert_eq!(found, Rect { left: 0, top: 0, right: right.wrapping_sub(left), bottom: bottom.wrapping_sub(top) });
    }
}
