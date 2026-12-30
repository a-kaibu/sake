use super::{Rows, Strip, overlay};
use crate::stretch::Stretch;
use proptest::prelude::*;
use sake_geom::{Point, Size};
use sake_raster::gdi::region::Area;

fn picture(width: i64, height: i64) -> Vec<u32> {
    (1..=u32::try_from(width.saturating_mul(height)).unwrap()).map(|i| i.wrapping_mul(0x9e37_79b9)).collect()
}

/// 行ごとの写しは、画素ごとの写像と同じ値になり、一画素に決まらない縮小だけを断る。
fn check(source: (i64, i64), target: (i64, i64), mode: u32, part: Area) {
    let pixels = picture(source.0, source.1);
    let stretch = Stretch { source: Size { width: source.0, height: source.1 }, target: Size { width: target.0, height: target.1 }, origin: Point { x: 3, y: 4 }, mode };
    let one = |span: std::ops::Range<i64>| span.start >= 0 && span.end.saturating_sub(span.start) == 1;
    let folds = (part.left..part.right).any(|x| !one(stretch.columns(x.saturating_sub(3)).unwrap()))
        || (part.top..part.bottom).any(|y| !one(stretch.lines(y.saturating_sub(4)).unwrap()));
    let Some(rows) = Rows::scaled(&pixels, &stretch, part) else {
        assert!(folds, "{source:?} → {target:?} mode={mode}");
        return;
    };
    assert!(!folds);
    for (at, y) in (part.top..part.bottom).enumerate() {
        let expected: Vec<_> = (part.left..part.right).map(|x| stretch.pixel(&pixels, Point { x, y }).unwrap()).collect();
        assert_eq!(rows.row(at), Some(&expected[..]), "{source:?} → {target:?} mode={mode} {y}");
    }
    assert_eq!(rows.row(usize::try_from(part.bottom.saturating_sub(part.top)).unwrap()), None);
    if target.0 == source.0 {
        assert_eq!(rows.built(), 0);
    }
    let longer = Stretch { source: Size { width: source.0, height: source.1.saturating_add(1) }, ..stretch };
    assert!(Rows::scaled(&pixels, &longer, part).is_none(), "転送元の行が足りない");
    let outside = Area { right: target.0.saturating_add(4), ..part };
    assert!(Rows::scaled(&pixels, &stretch, outside).is_none(), "転送先の矩形の外");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn an_unscaled_clip_borrows_just_the_selected_columns(x in -16i64..16, y in -16i64..16, left in 0i64..12, top in 0i64..10, mode in 0u32..=4) {
        let pixels = picture(13, 11);
        let size = Size { width: 13, height: 11 };
        let stretch = Stretch { source: size, target: size, origin: Point { x, y }, mode };
        let part = Area { left: x.saturating_add(left), right: x.saturating_add(12), top: y.saturating_add(top), bottom: y.saturating_add(10) };
        let rows = Rows::scaled(&pixels, &stretch, part).unwrap();
        let consecutive = matches!(rows.rows, super::Lines::Consecutive { .. });
        prop_assert!(consecutive);
        for (n, line) in pixels.as_chunks::<13>().0.iter().take(10).skip(usize::try_from(top).unwrap()).enumerate() {
            let wanted = line.get(usize::try_from(left).unwrap()..12).unwrap();
            prop_assert!(std::ptr::eq(rows.row(n).unwrap(), wanted));
        }
        prop_assert_eq!(rows.row(usize::try_from(10i64.saturating_sub(top)).unwrap()), None);
        prop_assert_eq!(rows.row(usize::MAX), None);
        for outside in [Area { left: x.saturating_sub(1), ..part }, Area { right: x.saturating_add(14), ..part }, Area { top: y.saturating_sub(1), ..part }, Area { bottom: y.saturating_add(12), ..part }] {
            prop_assert!(Rows::scaled(&pixels, &stretch, outside).is_none());
        }
    }

    #[test]
    fn scaled_rows_match_pointwise(sw in 1i64..13, sh in 1i64..13, dw in 1i64..13, dh in 1i64..13, mode in 1u32..=3, last_column in any::<bool>()) {
        let area = Area::at(Point { x: 3, y: 4 }, Size { width: dw, height: dh });
        let part = if last_column { Area { left: area.right.saturating_sub(1), top: area.top.saturating_add(dh / 2), ..area } } else { area };
        check((sw, sh), (dw, dh), mode, part);
    }

    #[test]
    fn packed_rows_are_consecutive_chunks(len in 0usize..40, width in 0usize..9, at in 0usize..45) {
        let pixels: Vec<u32> = (0..u32::try_from(len).unwrap()).collect();
        let rows = Rows::packed(&pixels, width);
        let expected = if width == 0 { None } else { pixels.chunks_exact(width).nth(at) };
        prop_assert_eq!(rows.row(at), expected);
        prop_assert_eq!(rows.built(), 0);
    }

    #[test]
    fn an_overlaid_row_changes_only_the_shared_columns(left in 0usize..6, len in 0usize..6, from in 0usize..12, width in 0u32..6) {
        let row: Vec<u32> = (0..width).map(|at| 0x8000_0000 | at).collect();
        let mut line = vec![[0x6c; 4]; len];
        overlay(&mut line, left, Strip { from, row: &row });
        for (at, quad) in line.iter().enumerate() {
            let source = left.saturating_add(at).checked_sub(from).and_then(|at| row.get(at));
            prop_assert_eq!(u32::from_le_bytes(*quad), source.copied().unwrap_or(0x6c6c_6c6c));
        }
    }
}

#[test]
fn enlarging_builds_each_source_row_once() {
    let pixels = picture(12, 10);
    let stretch = Stretch { source: Size { width: 12, height: 10 }, target: Size { width: 96, height: 80 }, origin: Point { x: 3, y: 4 }, mode: 3 };
    let rows = Rows::scaled(&pixels, &stretch, Area::at(Point { x: 3, y: 4 }, Size { width: 96, height: 80 })).unwrap();
    assert_eq!(rows.built(), 960);
}
