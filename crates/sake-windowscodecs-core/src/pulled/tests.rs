//! 源から引く行の進みの性質。

use proptest::prelude::*;

use super::{Pull, Wanted};
use crate::grid::Grid;

proptest! {
    /// 前の行は左の端から、頼んだ行は頼んだ列から読む。一度に読む源は、矩形の手前と残りを分けて読む。
    #[test]
    fn rows_before_the_rectangle_are_read_from_the_left_edge(x: u32, y in 1_u32..0x4000_0000, back in 1_u32..0x4000_0000, left: u32, at_once: bool) {
        let down = y.saturating_sub(back.min(y));
        let ahead = Pull { x, y, down, left, at_once };
        prop_assert!(ahead.before());
        prop_assert_eq!(ahead.start(), 0);
        prop_assert_eq!(ahead.count(), if at_once { y.saturating_sub(down) } else { 1 });
        let inside = Pull { down: y, ..ahead };
        prop_assert!(!inside.before());
        prop_assert_eq!(inside.start(), x);
        prop_assert_eq!(inside.count(), if at_once { left } else { 1 });
    }

    /// 読み終えると行は読んだ数だけ進み、残りは同じ数だけ減る。書く所は矩形の上の端からの行。
    #[test]
    fn a_read_advances_by_its_rows(x: u32, y: u32, down: u32, left: u32, at_once: bool, at: u32, stride: u32, index: u32) {
        let pull = Pull { x, y, down, left, at_once };
        let after = pull.advanced();
        prop_assert_eq!(after.down, down.wrapping_add(pull.count()));
        prop_assert_eq!(after.left, left.wrapping_sub(pull.count()));
        prop_assert_eq!(pull.line(index).down, down.wrapping_add(index));
        let buffer = Grid { at, stride };
        prop_assert_eq!(Pull { down: y, ..pull }.written(buffer), at);
        prop_assert_eq!(Pull { down: y.wrapping_add(index), ..pull }.written(buffer), buffer.row(index));
    }

    /// 読む行は頼んだ行と前の行の和。置き場はその多い方が収まる。
    #[test]
    fn the_wanted_rows_include_the_lead(lead in 0_u32..0x1000, ahead in 0_u32..0x1000, height in 0_u32..0x1000, row in 0_u32..0x1000) {
        let wanted = Wanted { y: lead.saturating_add(ahead), height, lead };
        prop_assert_eq!(wanted.count(), ahead.saturating_add(height));
        prop_assert_eq!(wanted.room(row), Some(row.saturating_mul(height.max(ahead))));
    }
}
