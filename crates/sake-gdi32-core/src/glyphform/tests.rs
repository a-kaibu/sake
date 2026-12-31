//! 字の形の性質: 画素の升目に揃った長方形の輪郭は、その画素だけを満たす。

use proptest::prelude::*;
use sake_font::cleartype::{Dropout, Point};
use sake_font::sysface::Hinted;
use sake_geom::Size;

use super::*;

mod pixels;

/// 画素 [0, width) × [0, height) の長方形の輪郭 (時計回り、1/64 画素)。
fn rectangle(width: i64, height: i64) -> Vec<Vec<Point>> {
    let (right, top) = (width.saturating_mul(64), height.saturating_mul(64));
    let corner = |x, y| Point { x, y, on: true };
    vec![vec![corner(0, 0), corner(0, top), corner(right, top), corner(right, 0)]]
}

fn shade() -> impl Strategy<Value = Shade> {
    prop_oneof![Just(Shade::Bit), Just(Shade::Of4), Just(Shade::Of16), Just(Shade::Of64)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_rectangle_fills_its_pixels(width in 1i64..8, height in 1i64..8, shade in shape_and_room(), bold in any::<bool>()) {
        let (shade, room) = shade;
        let glyph = Hinted { contours: rectangle(width, height), dropout: Dropout::Off, advance: 0 };
        let drawn = form(&glyph, shade, bold, LineBox { bottom: 0, top: height.saturating_add(room) }).expect("行の箱に掛かる長方形");
        prop_assert_eq!((drawn.left, drawn.top, drawn.above), (0, height, 0));
        prop_assert_eq!((drawn.width, drawn.height), (width.saturating_add(i64::from(bold)), height));
        let rows = drawn.visible().expect("行の箱の中の行");
        for row in rows {
            let full = vec![shade.full(); usize::try_from(drawn.width).expect("幅")];
            prop_assert_eq!(row, &full);
        }
        let lit_columns = raster(&glyph.contours, Size { width: 1, height: 1 }, Dropout::Off).expect("走査").lit;
        prop_assert_eq!(lit_columns.len(), usize::try_from(height).expect("高さ"));
    }

    #[test]
    fn overlapping_spans_light_a_column_once(spans in proptest::collection::vec((-20i64..20, 1i64..12).prop_map(|(start, length)| (start, start.saturating_add(length))), 0..6)) {
        let want: Vec<i64> = (-20..32).filter(|column| spans.iter().any(|(start, end)| (*start..*end).contains(column))).collect();
        prop_assert_eq!(lit(spans), want);
    }
}

/// 形と、長方形の上に空ける行の数。
fn shape_and_room() -> impl Strategy<Value = (Shade, i64)> {
    (shade(), 0i64..3)
}
