//! 領域の境と空かどうかの性質。

use proptest::prelude::*;

use super::*;

fn rect() -> impl Strategy<Value = [Real; 4]> {
    prop::array::uniform4(-50_i32..50).prop_map(|values| values.map(Real::from_int))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_bounds_and_emptiness_follow_the_rectangles(one in rect(), rects in prop::collection::vec(rect(), 0..5)) {
        let page = Page::FIRST;
        prop_assert_eq!(Region::Everything.bounds(), LIMITS);
        prop_assert!(!Region::Everything.is_empty(page));
        prop_assert_eq!(Region::Rect(one).bounds(), one);
        prop_assert_eq!(Region::Rect(one).is_empty(page), page.misses(one));
        let several = Region::Rects(rects.clone());
        prop_assert_eq!(several.bounds(), bounding(&rects));
        prop_assert_eq!(several.is_empty(page), rects.iter().all(|&rect| page.misses(rect)));
    }
}
