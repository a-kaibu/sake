//! em の単位の値を画素にする計算の性質の試験。

use super::{Em, across};
use proptest::prelude::*;

proptest! {
    /// 平均の幅が割り切れる大きさを返すときは、その大きさで平均の幅がちょうど `width` になること。
    #[test]
    fn across_gives_back_the_asked_average(width in 1i32..4000, average in 1i16..3000, y in any::<u32>()) {
        if let Some(ppem) = across(width, y, average, 2048) {
            prop_assert_eq!(Em { ppem, upm: 2048 }.unsigned(u32::try_from(average).unwrap_or_default()), Some(width));
        }
    }
}
