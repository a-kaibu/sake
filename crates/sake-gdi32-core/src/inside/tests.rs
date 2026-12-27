use proptest::prelude::*;
use sake_raster::gdi::figure::Segment;
use sake_raster::gdi::wide::Cap;

use super::*;

fn area() -> impl Strategy<Value = Area> {
    (-100i64..100, -100i64..100, 1i64..60, 1i64..60).prop_map(|(left, top, width, height)| Area { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 帯は、内側の矩形の外の画素をちょうど覆う。行は要る範囲に切る。
    #[test]
    fn frame_rows_cover_what_the_inset_leaves(area in area(), pen in 1i64..20, first in -120i64..120, rows in 1i64..80) {
        let range = first..first.saturating_add(rows);
        let found = frame_rows(area, pen, range.clone());
        let hole = inset(area, pen);
        for y in area.top.max(range.start)..area.bottom.min(range.end) {
            let spans = &found.iter().find(|(row, _)| *row == y).unwrap().1;
            for x in area.left..area.right {
                let inside_hole = hole.left <= x && x < hole.right && hole.top <= y && y < hole.bottom;
                prop_assert_eq!(spans.iter().any(|&(from, to)| from <= x && x < to), !inside_hole);
            }
        }
        prop_assert!(found.iter().all(|(y, _)| range.contains(y) && (area.top..area.bottom).contains(y)));
    }

    /// 幅か高さが太さと同じときだけ中心線が潰れた形で、点は丸いペン、線は両端から半幅だけ内の平らな端。
    #[test]
    fn a_collapsed_rectangle_is_a_stroke(area in area(), pen in 1i64..20) {
        let (width, height) = (area.right.saturating_sub(area.left), area.bottom.saturating_sub(area.top));
        match centre(area, pen).unwrap() {
            Centre::Frame => prop_assert!(width != pen && height != pen || width < pen || height < pen),
            Centre::Line(figure, cap, _) => {
                prop_assert!(width == pen || height == pen);
                let half = pen.saturating_mul(8);
                if figure.segments.is_empty() {
                    prop_assert_eq!((width, height, cap), (pen, pen, Cap::Round));
                } else {
                    prop_assert_eq!(cap, Cap::Flat);
                    let Some(Segment::Line(end)) = figure.segments.first() else { panic!("線でない") };
                    let upright = width == pen;
                    let near = if upright { area.left } else { area.top }.saturating_mul(16).saturating_add(half);
                    let cross = |(x, y): (i64, i64)| if upright { x } else { y };
                    prop_assert_eq!((cross(figure.start), cross(*end)), (near, near));
                }
            }
        }
    }
}
