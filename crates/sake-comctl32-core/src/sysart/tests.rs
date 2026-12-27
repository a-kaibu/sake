use proptest::prelude::*;

use sake_raster::geom::{Point, Size};

use super::{ALL, Art, GRID};

fn square(side: u32) -> Size<u32> {
    Size { width: side, height: side }
}

proptest! {
    /// 一覧の番号は、その番号の絵へ戻る。
    #[test]
    fn a_number_names_its_art(index in 0..ALL.len()) {
        let art = Art::at(index).unwrap();
        prop_assert_eq!(Art::at(usize::try_from(art.number()).unwrap()), Some(art));
    }

    /// 枠の中の画素は枠の左上からの画素で、枠の左と上は透ける。
    #[test]
    fn a_frame_pixel_is_relative_to_its_corner(index in 0..ALL.len(), left in 0i32..64, top in 0i32..64, x in 0u32..80, y in 0u32..80) {
        let art = Art::at(index).unwrap();
        let expected = x.checked_sub(left.unsigned_abs()).zip(y.checked_sub(top.unsigned_abs())).and_then(|(x, y)| art.pixel(square(16), Point { x, y }));
        prop_assert_eq!(art.pixel_in(square(16), Point { x: left, y: top }, Point { x, y }), expected);
    }

    /// 大きい絵の画素は、升目の大きさの絵の対応する画素と同じ (引き伸ばし)。
    #[test]
    fn scaled_pixels_follow_the_grid(index in 0..ALL.len(), factor in 1u32..5, x in 0u32..80, y in 0u32..80) {
        let art = Art::at(index).unwrap();
        let size = GRID.saturating_mul(factor);
        let expected = if x < size && y < size { art.pixel(square(GRID), Point { x: x.checked_div(factor).unwrap(), y: y.checked_div(factor).unwrap() }) } else { None };
        prop_assert_eq!(art.pixel(square(size), Point { x, y }), expected);
    }
}

#[test]
fn every_art_is_distinct_and_visible() {
    let picture = |art: Art| (0..GRID).flat_map(|y| (0..GRID).map(move |x| art.pixel(square(GRID), Point { x, y }))).collect::<Vec<_>>();
    for (at, art) in ALL.iter().enumerate() {
        assert!(picture(*art).iter().any(Option::is_some));
        for other in &ALL[..at] {
            assert_ne!(picture(*art), picture(*other), "{art:?} {other:?}");
        }
    }
}
