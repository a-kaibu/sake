//! 画素の書き換え。

use proptest::prelude::*;
use sake_gdi32_core::surface::Rgb;

use super::{Edit, WHITE, speckle};
use crate::pixels::{Cell, cleared, screen};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 書き換えは、0、上の 8 ビットを落とした値、網の白。
    #[test]
    fn edits(x in 0..64_u32, y in 0..64_u32, old: u32) {
        let at = Cell { x, y };
        prop_assert_eq!(Edit::Zero.pixel(at, old), 0);
        prop_assert_eq!(Edit::Cleared.pixel(at, old), cleared(old));
        prop_assert_eq!(Edit::Screen.pixel(at, old), screen(at, old));
        prop_assert!(WHITE == 0x00FF_FFFF);
    }

    /// 覆う所のマスクが白い画素は、色になる。
    #[test]
    fn speckles(x in 0..64_u32, y in 0..64_u32, image: u32) {
        let color = Rgb { red: 9, green: 8, blue: 7 };
        let at = Cell { x, y };
        prop_assert_eq!(speckle(at, Some(image), Some(0), color), speckle(at, Some(image), None, color));
    }
}
