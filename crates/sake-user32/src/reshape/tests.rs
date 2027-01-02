//! 描き直しの領域と、大きさの変わった更新の領域の試験。

use sake_geom::{Point, Size};
use proptest::prelude::{Strategy, prop_assert_eq, proptest};

use super::{moved, resized};
use sake_gdi32::surface::{Area, Region};
use crate::Rect;
use crate::seat::tests::rect;

/// 試す画面の広さ。
const SPAN: i32 = 40;

/// 新しい長方形の端 `new` から数えた座標 `at` を、前の長方形の端 `old` から数えた座標にする。
const fn carried(at: i32, new: i32, old: i32) -> i32 {
    old.saturating_add(at.saturating_sub(new))
}

/// 左上と大きさの小さい長方形。
fn small() -> impl Strategy<Value = Rect> {
    (0..12i32, 0..12i32, 8..20i32, 8..20i32).prop_map(|(left, top, width, height)| rect(left, top, width, height))
}

/// 上 3・他 1 の縁を除いたクライアント。
fn client(window: Rect) -> Rect {
    Rect { left: window.left.saturating_add(1), top: window.top.saturating_add(3), right: window.right.saturating_sub(1), bottom: window.bottom.saturating_sub(1) }
}

/// クライアントに切り詰めた、描き直しを待つ領域。
fn pending(window: Rect) -> impl Strategy<Value = Region> {
    (0..20i64, 0..20i64, 0..20i64, 0..20i64).prop_map(move |(left, top, right, bottom)| {
        let Size { width, height } = client(window).size();
        Region::rect(Area { left, top, right, bottom }.intersect(Area::at(Point { x: 0, y: 0 }, Size { width: i64::from(width), height: i64::from(height) })))
    })
}

/// 画面の点をクライアントの点にする。
fn inner(window: Rect, x: i32, y: i32) -> (i64, i64) {
    let area = client(window);
    (i64::from(x.saturating_sub(area.left)), i64::from(y.saturating_sub(area.top)))
}

proptest! {
    #[test]
    fn resizing_repaints_all_but_the_drawn_client((old, update) in small().prop_flat_map(|old| (proptest::prelude::Just(old), pending(old))), new in small()) {
        let exposed = resized([old, client(old)], [new, client(new)], &update);
        for y in 0..SPAN {
            for x in 0..SPAN {
                let (cx, cy) = inner(new, x, y);
                let drawn = client(new).contains(Point { x, y }) && client(old).contains(Point { x: carried(x, client(new).left, client(old).left), y: carried(y, client(new).top, client(old).top) }) && !update.contains(Point { x: cx, y: cy });
                prop_assert_eq!(exposed.update.contains(Point { x: cx, y: cy }), client(new).contains(Point { x, y }) && !drawn);
                prop_assert_eq!(exposed.frame.contains(Point { x: i64::from(x), y: i64::from(y) }), (old.contains(Point { x, y }) || new.contains(Point { x, y }) || update.contains(Point { x: cx, y: cy })) && !drawn);
            }
        }
    }

    #[test]
    fn moving_repaints_the_uncovered_and_pending_parts((old, update) in small().prop_flat_map(|old| (proptest::prelude::Just(old), pending(old))), dx in 0..10i32, dy in 0..10i32) {
        let new = Rect {
            left: old.left.saturating_add(dx), top: old.top.saturating_add(dy),
            right: old.right.saturating_add(dx), bottom: old.bottom.saturating_add(dy),
        };
        let frame = moved(old, [new, client(new)], &update);
        for y in 0..SPAN {
            for x in 0..SPAN {
                let (cx, cy) = inner(new, x, y);
                prop_assert_eq!(frame.contains(Point { x: i64::from(x), y: i64::from(y) }), old.contains(Point { x, y }) && !new.contains(Point { x, y }) || update.contains(Point { x: cx, y: cy }));
            }
        }
    }
}
