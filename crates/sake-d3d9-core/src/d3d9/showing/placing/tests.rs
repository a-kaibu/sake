//! 切り落としの性質。実機の記録の矩形と比べる。

use proptest::prelude::*;
use sake_raster::geom::Size;

use super::*;
use crate::common::stretching::edges;

fn placed_in(source: Option<[i32; 4]>, target: Option<[i32; 4]>, (width, height): (u32, u32)) -> Option<[[i64; 4]; 2]> {
    placed(Presented { source, target, surface: Size { width, height }, client: Size { width: 64, height: 48 } }).map(edges)
}

/// guest/d3d9present.golden の、両方の矩形が始めの側にはみ出す場合。
#[test]
fn clipped_rects_match_windows() {
    let (source, target) = (Some([-3, 0, 13, 48]), Some([-5, -7, 70, 60]));
    assert_eq!(placed_in(source, target, (64, 48)), Some([[1, 6, 12, 40], [10, 0, 64, 48]]));
    assert_eq!(placed_in(source, target, (32, 24)), Some([[1, 6, 12, 24], [10, 0, 64, 26]]));
    assert_eq!(placed_in(Some([8, 8, 8, 20]), None, (64, 48)), None);
    assert_eq!(placed_in(None, Some([70, 0, 90, 48]), (64, 48)), None);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn placed_windows_stay_inside(source in proptest::option::of([-80..90i32, -80..90i32, -80..90i32, -80..90i32]), target in proptest::option::of([-80..90i32, -80..90i32, -80..90i32, -80..90i32]), surface in (1..70u32, 1..70u32)) {
        let empty = |rect: Option<[i32; 4]>| rect.is_some_and(|[left, top, right, bottom]| left >= right || top >= bottom);
        let got = placed_in(source, target, surface);
        prop_assert!(got.is_none() || !(empty(source) || empty(target)));
        if let Some([[left, top, right, bottom], [x, y, end, under]]) = got {
            prop_assert!(left < right && top < bottom);
            prop_assert!(0 <= x && x < end && end <= 64 && 0 <= y && y < under && under <= 48);
            // 裏の面の区間は、面の近くに収まる (はみ出しは丸めの 1 だけ)。
            let (wide, tall) = (i64::from(surface.0), i64::from(surface.1));
            prop_assert!(left >= -1 && right <= wide.saturating_add(1) && top >= -1 && bottom <= tall.saturating_add(1));
        }
    }
}
