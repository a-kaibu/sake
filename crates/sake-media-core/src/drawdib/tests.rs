//! DrawDibDraw の矩形の試験。

use proptest::prelude::*;

use sake_geom::{Point, Size};

use super::{Place, placed};

#[test]
fn the_source_is_clipped_to_the_image() {
    let place = |size: (i32, i32), from: (i32, i32), source: (i32, i32)| Place { to: Point { x: 2, y: 3 }, size: Size::from(<[i32; 2]>::from(size)), from: Point::from(<[i32; 2]>::from(from)), source: Size::from(<[i32; 2]>::from(source)) };
    let image = Size { width: 8, height: 6 };
    assert_eq!(placed(place((-1, -1), (0, 0), (-1, -1)), image), Some(place((8, 6), (0, 0), (8, 6))));
    assert_eq!(placed(place((8, 6), (4, 3), (8, 6)), image), Some(place((4, 3), (4, 3), (4, 3))));
    assert_eq!(placed(place((16, 12), (0, 0), (8, 6)), image), Some(place((16, 12), (0, 0), (8, 6))));
    for refused in [place((16, 12), (4, 3), (8, 6)), place((8, 6), (-1, 0), (8, 6)), place((8, 6), (1, 0), (-1, 6)), place((-2, 6), (0, 0), (8, 6))] {
        assert_eq!(placed(refused, image), None, "{refused:?}");
    }
}

proptest! {
    /// 画像に収めた矩形の行は、下から数えても画像の中にあり、上と下から数えた行の和が画像の高さになる。
    #[test]
    fn rows_count_from_the_bottom(size in [0i32..50, 0i32..50].prop_map(Size::from), from in [0i32..60, 0i32..60].prop_map(Point::from), (width, height) in (0i32..40, 0i32..40), turned in any::<bool>()) {
        let image = Size { width, height };
        let given = Size { width, height: if turned { height.saturating_neg() } else { height } };
        let place = placed(Place { to: Point { x: 0, y: 0 }, size, from, source: size }, given).expect("等倍は画像に収まる");
        if place.source.height > 0 {
            let below = place.below(image);
            prop_assert!(below >= 0);
            prop_assert_eq!(below.saturating_add(place.source.height).saturating_add(from.y), height);
        }
        prop_assert_eq!(place.source, place.size);
    }
}
