//! マウスの計算の性質の試験。

use proptest::prelude::*;

use super::{ScreenLength, Travel, absolute_pixel, unaccelerated};

/// 任意の動き。
fn travel() -> impl Strategy<Value = Travel> {
    (any::<i32>(), any::<i32>(), any::<i32>()).prop_map(|(x, y, wheel)| Travel { x, y, wheel })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 足した動きは差で戻る。
    #[test]
    fn a_travel_comes_back_as_the_difference(first in travel(), second in travel()) {
        prop_assert_eq!(first.and(second).since(first), second);
    }

    /// 加速を戻すと大きさは増えず、向きは変わらない。
    #[test]
    fn unaccelerating_never_grows(moved in any::<i32>()) {
        let read = unaccelerated(moved);
        prop_assert!(read.unsigned_abs() <= moved.unsigned_abs());
        prop_assert!(read == 0 || (read < 0) == (moved < 0));
    }

    /// 絶対の座標は画面の中の画素になる。
    #[test]
    fn an_absolute_point_is_on_the_screen(at in 0i32..=0xFFFF, extent in 1i32..100_000) {
        let pixel = absolute_pixel(at, ScreenLength(extent)).unwrap();
        prop_assert!(pixel >= 0 && pixel < extent);
    }
}
