use super::Stretch;
use proptest::prelude::*;
use sake_geom::{Point, Size};

fn stretch(source: (i64, i64), target: (i64, i64), mode: u32) -> Stretch {
    Stretch { source: Size { width: source.0, height: source.1 }, target: Size { width: target.0, height: target.1 }, origin: Point { x: 3, y: 5 }, mode }
}

#[test]
fn spans_cover_rounding_boundaries() {
    let spans = |source, target, mode, other_unscaled: bool| {
        let height = if other_unscaled { (1, 1) } else { (1, 2) };
        let stretch = stretch((source, height.0), (target, height.1), mode);
        (0..target).map(|at| stretch.columns(at).unwrap()).collect::<Vec<_>>()
    };
    for mode in [1, 2] {
        assert_eq!(spans(5, 3, mode, true), [0..1, 1..3, 3..5]);
    }
    // kikizake scale-x/y。別の軸も伸縮するときは中央を選び、末尾の特例を使わない。
    assert_eq!(spans(3, 4, 3, true), [0..1, 1..2, 2..3, 2..3]);
    assert_eq!(spans(3, 4, 3, false), [0..1, 1..2, 1..2, 2..3]);
    assert_eq!(spans(4, 3, 3, true), [0..1, 1..2, 2..3]);
    assert_eq!(spans(4, 3, 3, false), [0..1, 2..3, 3..4]);
    assert_eq!(stretch((i64::MAX, 1), (2, 1), 3).columns(1), None);
}

// 行の帯や単一点の近道を使わず、各座標を一次元の添字に戻して畳む。空の元画像は黒。
fn pointwise(stretch: &Stretch, pixels: &[u32], x: i64, y: i64) -> u32 {
    let mut result = if stretch.mode == 1 { u32::MAX } else { 0 };
    for line in stretch.lines(y).unwrap() {
        for column in stretch.columns(x).unwrap() {
            let index = usize::try_from(line.saturating_mul(stretch.source.width).saturating_add(column)).unwrap();
            let value = pixels.get(index).copied().unwrap_or(0);
            result = if stretch.mode == 1 { result & value } else { result | value };
        }
    }
    result
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn pixels_match_pointwise_reduction(sw in 0i64..13, sh in 0i64..13, dw in 1i64..13, dh in 1i64..13, mode in 1u32..=3) {
        let pixels: Vec<u32> = (1..=u32::try_from(sw.saturating_mul(sh)).unwrap()).map(|i| i.wrapping_mul(0x9e37_79b9)).collect();
        let stretch = stretch((sw, sh), (dw, dh), mode);
        for y in 0..dh {
            for x in 0..dw {
                let actual = stretch.pixel(&pixels, Point { x: x.saturating_add(3), y: y.saturating_add(5) });
                prop_assert_eq!(actual, Some(pointwise(&stretch, &pixels, x, y)));
            }
        }
    }

    #[test]
    fn a_single_source_pixel_is_the_one_of_the_span(sw in 0i64..13, sh in 0i64..13, dw in 1i64..13, dh in 1i64..13, mode in 1u32..=3, x in -2i64..20, y in -2i64..20) {
        let stretch = stretch((sw, sh), (dw, dh), mode);
        let expected = |at: i64, source: i64, target: i64, span: Option<std::ops::Range<i64>>| {
            let span = span.filter(|_| (0..target).contains(&at))?;
            let one = (0..source).contains(&span.start) && span.end.saturating_sub(span.start) == 1;
            one.then(|| usize::try_from(span.start).unwrap())
        };
        let (column, line) = (x.saturating_sub(3), y.saturating_sub(5));
        prop_assert_eq!(stretch.column(x), expected(column, sw, dw, stretch.columns(column)));
        prop_assert_eq!(stretch.line(y), expected(line, sh, dh, stretch.lines(line)));
    }
}
