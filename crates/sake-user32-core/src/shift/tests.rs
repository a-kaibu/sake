//! スクロールの性質の試験。領域を点の集まりとして一つずつ確かめる。

use sake_raster::geom::Point;
use sake_geom::Rect;
use proptest::prelude::{ProptestConfig, Strategy, prop_assert, prop_assert_eq, proptest};
use sake_raster::gdi::region::{Area, Region};

use super::{Clipping, Stride, copy_within, scrolled};

const CLIENT: Area = Area { left: 0, top: 0, right: 24, bottom: 20 };

/// クライアントからはみ出すこともある長方形。
fn area() -> impl Strategy<Value = Area> {
    (-4i64..24, -4i64..20, 0i64..20, 0i64..16).prop_map(|(left, top, width, height)| Area { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// 書く点は切り抜きの中で、点も元も前の更新の領域に無く、描き直しの点と重ならない。元の点はどちらかに入る。
    #[test]
    fn a_scroll_copies_or_repaints_every_source_point(part in proptest::option::of(area()), clip in proptest::option::of(area()), dx in -26i64..26, dy in -22i64..22, dirty in area()) {
        let dirty = Region::rect(dirty.intersect(CLIENT));
        let got = scrolled(&Region::rect(CLIENT), part, clip, Point { x: dx, y: dy }, &dirty);
        let inside = |area: Option<Area>, x: i64, y: i64| CLIENT.contains(Point { x, y }) && area.is_none_or(|area| area.contains(Point { x, y }));
        for y in -2i64..22 {
            for x in -2i64..26 {
                let (from_x, from_y) = (x.saturating_sub(dx), y.saturating_sub(dy));
                let source = inside(part, x, y) && inside(clip, x, y);
                if got.copy.contains(Point { x, y }) {
                    prop_assert!(inside(clip, x, y) && inside(part, from_x, from_y) && inside(clip, from_x, from_y));
                    let holds = !dirty.contains(Point { x, y }) && !dirty.contains(Point { x: from_x, y: from_y });
                    prop_assert!(holds);
                    let holds = !got.changed.contains(Point { x, y });
                    prop_assert!(holds);
                }
                if source && (dx, dy) != (0, 0) {
                    let holds = got.copy.contains(Point { x, y }) || got.changed.contains(Point { x, y });
                    prop_assert!(holds);
                }
                if (dx, dy) == (0, 0) {
                    let holds = !got.copy.contains(Point { x, y }) && !got.changed.contains(Point { x, y });
                    prop_assert!(holds);
                }
            }
        }
    }
}

proptest! {
    #[test]
    fn copied_pixels_come_from_the_source(dx in -4i64..4, dy in -4i64..4, left in 0i64..6, top in 0i64..6) {
        let width = 6u32;
        let before: Vec<u8> = (0..144u8).collect();
        let mut canvas = before.clone();
        let copy = Region::rect(Area { left, top, right: 6, bottom: 6 });
        copy_within(&mut canvas, Stride(width), &copy, Point { x: dx, y: dy });
        for y in 0i64..6 {
            for x in 0i64..6 {
                let at = |x: i64, y: i64| usize::try_from(y.saturating_mul(6).saturating_add(x).saturating_mul(4)).unwrap_or(0);
                let (sx, sy) = (x.saturating_sub(dx), y.saturating_sub(dy));
                let taken = x >= left && y >= top && (0..6).contains(&sx) && (0..6).contains(&sy);
                let source = if taken { at(sx, sy) } else { at(x, y) };
                prop_assert_eq!(canvas.get(at(x, y)), before.get(source));
            }
        }
    }
}

proptest! {
    #[test]
    fn a_visible_part_leaves_out_the_parent_edge(left in 0i32..30, top in 0i32..30, x in -2i64..26, y in -2i64..22) {
        let client = Rect { left, top, right: left.saturating_add(24), bottom: top.saturating_add(20) };
        let parent = Rect { left: 0, top: 0, right: 40, bottom: 36 };
        let seen = Clipping { client, parent }.visible();
        let (screen_x, screen_y) = (x.saturating_add(i64::from(left)), y.saturating_add(i64::from(top)));
        let held = |rect: Rect<i32>| (i64::from(rect.left)..i64::from(rect.right)).contains(&screen_x) && (i64::from(rect.top)..i64::from(rect.bottom)).contains(&screen_y);
        prop_assert_eq!(seen.contains(Point { x, y }), held(client) && held(parent));
    }
}

proptest! {
    #[test]
    fn a_part_moves_with_its_client(left in -100i32..100, top in -100i32..100, x in 0i64..100, y in 0i64..100) {
        let client = Rect { left, top, right: left.saturating_add(200), bottom: top.saturating_add(200) };
        let got = super::part_on_screen(client, Area { left: x, top: y, right: x.saturating_add(5), bottom: y.saturating_add(7) });
        prop_assert_eq!(i64::from(got.left), i64::from(left).saturating_add(x));
        prop_assert_eq!(i64::from(got.top), i64::from(top).saturating_add(y));
        prop_assert_eq!((got.right.saturating_sub(got.left), got.bottom.saturating_sub(got.top)), (5, 7));
    }
}
