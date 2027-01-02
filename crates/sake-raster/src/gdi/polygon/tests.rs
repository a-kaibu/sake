//! 多角形の走査と領域。

use sake_geom::FillRule;
use proptest::prelude::*;

use super::{region, regions, rows};
use crate::division::ceil_div;
use crate::geom::{Point, Rect};

proptest! {
    /// 交互の塗りの一組は、図形ごとの領域の点の排他的論理和。同じ図形を重ねると交互では消え、巻き数では一つのときと同じ点を塗る。
    #[test]
    fn loops_fill_together(loops in prop::collection::vec(prop::collection::vec((-12i32..12, -12i32..12), 3..6), 1..4)) {
        let inside = |held: &super::Held, x, y| held.points().contains(Point { x, y });
        let all = regions(&loops, FillRule::Alternate);
        let each: Vec<_> = loops.iter().map(|corners| region(corners, FillRule::Alternate)).collect();
        let twice: Vec<_> = loops.iter().chain(&loops).cloned().collect();
        let (gone, wound, once) = (regions(&twice, FillRule::Alternate), regions(&twice, FillRule::Winding), regions(&loops, FillRule::Winding));
        prop_assert!(gone.points().is_empty());
        for y in -13..13 {
            for x in -13..13 {
                prop_assert_eq!(inside(&all, x, y), each.iter().filter(|held| inside(held, x, y)).count() % 2 == 1, "{} {}", x, y);
                prop_assert_eq!(inside(&wound, x, y), inside(&once, x, y), "{} {}", x, y);
            }
        }
    }

    /// 三角形の行の区間は、両端の正確な交点の天井から一画素も離れず、行は上端以上下端未満。
    #[test]
    fn convex_rows_lie_between_the_exact_edges(corners in prop::array::uniform3((-40i64..40, -40i64..40)), rule in prop::sample::select(&FillRule::EACH), from in -45i64..45, count in 0i64..90) {
        let all = rows(&[corners], rule, i64::MIN..i64::MAX);
        let [a, b, c] = corners;
        for (y, spans) in &all {
            let cross = |(from, to): ((i64, i64), (i64, i64))| {
                let (top, bottom) = if from.1 < to.1 { (from, to) } else { (to, from) };
                (top.1 <= *y && *y < bottom.1).then(|| {
                    let height = bottom.1.wrapping_sub(top.1);
                    ceil_div(top.0.wrapping_mul(height).wrapping_add(y.wrapping_sub(top.1).wrapping_mul(bottom.0.wrapping_sub(top.0))), height)
                })
            };
            let mut exact: Vec<i64> = [(a, b), (b, c), (c, a)].into_iter().filter_map(cross).collect();
            exact.sort_unstable();
            let ([(left, right)], [low, high]) = (spans.as_slice(), exact.as_slice()) else { return Err(TestCaseError::fail(format!("{y}: {spans:?} {exact:?}"))) };
            prop_assert!(left.abs_diff(*low) <= 1 && right.abs_diff(*high) <= 1, "{y}: {spans:?} {exact:?}");
        }
        let part = from..from.wrapping_add(count);
        prop_assert_eq!(rows(&[corners], rule, part.clone()), all.into_iter().filter(|(y, _)| part.contains(y)).collect::<Vec<_>>());
    }
}

/// 向きの和で塗ると、同じ向きに二度回る所も埋まる。
#[test]
fn winding_fills_what_turns_twice() {
    let square = |low: i64, high: i64| vec![(low, low), (high, low), (high, high), (low, high)];
    let nested = [square(0, 9), square(3, 6)];
    let row = |rule| rows(&nested, rule, 4..5);
    assert_eq!(row(FillRule::Alternate), [(4, vec![(0, 3), (6, 9)])]);
    assert_eq!(row(FillRule::Winding), [(4, vec![(0, 9)])]);
}

/// 囲む矩形が最後の行より下の頂点まで届くのは、一つの単純な図形でないときだけ。
#[test]
fn only_general_figures_reach_their_lowest_corner() {
    let bounds = |corners: &[(i32, i32)]| {
        let region = region(corners, FillRule::Alternate);
        (region.bounds(), region.points().areas().last().map(|area| area.bottom))
    };
    assert_eq!(bounds(&[(0, 0), (5, 0), (5, 4), (0, 4), (0, 0)]), (Some(Rect { left: 0, top: 0, right: 5, bottom: 4 }), Some(4)));
    // 細くて二行目から点の無い三角形。上下の向きが四度変わる図形では、下端が頂点まで届く。
    let (Some(simple), Some(low)) = bounds(&[(0, 0), (1, 0), (10, 9)]) else { panic!("空の領域") };
    assert_eq!((simple.bottom, low), (1, 1));
    let (Some(general), Some(low)) = bounds(&[(0, 0), (1, 1), (2, 0), (11, 9)]) else { panic!("空の領域") };
    assert_eq!((general.bottom, low), (9, 5));
}
