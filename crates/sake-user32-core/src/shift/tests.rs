//! スクロールの性質の試験。領域を点の集まりとして一つずつ確かめる。

use sake_raster::geom::Point;
use proptest::prelude::{ProptestConfig, Strategy, prop_assert, proptest};
use sake_raster::gdi::region::{Area, Region};

use super::scrolled;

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
        let got = scrolled(CLIENT, part, clip, Point { x: dx, y: dy }, &dirty);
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
