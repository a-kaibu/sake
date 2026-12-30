//! 字の並びの幅の足し方の性質の試験。

use super::kept_advance;
use crate::typeset::Spacing;
use proptest::prelude::*;

proptest! {
    /// 間隔が負でも幅のある字は 1 は進み、幅の無い字は負の間隔で動かないこと。
    #[test]
    fn a_negative_gap_keeps_a_visible_letter_moving(width in 0i64..=1_000_000, extra in any::<i32>()) {
        let moved = kept_advance(Spacing { width, extra: i64::from(extra) });
        prop_assert_eq!(moved, width.saturating_add(i64::from(extra)).max(i64::from(width > 0)));
    }
}
