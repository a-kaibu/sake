//! ダイアログの置き場の性質。

use proptest::prelude::*;
use sake_geom::{Point, Rect, Size};

use super::Placing;

fn placing(origin: (i32, i32), units: (i32, i32)) -> Placing {
    Placing {
        origin: Point { x: origin.0, y: origin.1 },
        units: Point { x: units.0, y: units.1 },
        base: Size { width: 6, height: 13 },
        outer: Size { width: 196, height: 169 },
        work: Rect { left: 0, top: 0, right: 1024, bottom: 720 },
    }
}

/// guest/dlgplace.golden の持ち主の位置・雛形の位置と、窓の左上。
#[test]
fn the_windows_record_is_placed() {
    let record = [
        ((100, 50), (0, 0), (100, 50)),
        ((100, 50), (20, 20), (130, 83)),
        ((100, 50), (-10, -10), (86, 35)),
        ((100, 50), (300, 40), (550, 115)),
        ((100, 50), (1000, 0), (828, 50)),
        ((100, 50), (0, 1000), (100, 547)),
        ((100, 50), (-500, -500), (0, 0)),
        ((800, 600), (-500, -500), (51, 0)),
        ((-100, -50), (300, 40), (350, 15)),
    ];
    for (origin, units, (x, y)) in record {
        assert_eq!(placing(origin, units).corner(), Some(Point { x, y }), "{origin:?} {units:?}");
    }
}

proptest! {
    #[test]
    fn a_dialog_stays_inside_the_work_area(origin: (i32, i32), units: (i32, i32), width in 1_i32..1200, height in 1_i32..900) {
        let asked = Placing { outer: Size { width, height }, ..placing(origin, units) };
        let corner = asked.corner();
        let fits = width <= 1024 && height <= 716;
        prop_assert_eq!(corner.is_some(), fits);
        if let Some(Point { x, y }) = corner {
            prop_assert!(x >= 0 && y >= 0);
            prop_assert!(x.saturating_add(width) <= 1024 && y.saturating_add(height) <= 716);
        }
    }
}
