//! 乱数の入力で性質を確かめる。

use proptest::prelude::*;

use super::{Dashes, Phase};
use crate::shape::smooth::{BIAS, Place};

proptest! {
    /// 次の線の始まりは、模様の番号と繰り返しの中に収まる。
    #[test]
    fn phases_stay_in_the_pattern(factor in 1u8.., x in -3000.0f32..3000.0, y in -3000.0f32..3000.0) {
        let dashes = Dashes { pattern: 0x5555, factor, phase: Phase::default() };
        let (from, to) = (Place { x: BIAS, y: BIAS }, Place { x: BIAS + x, y: BIAS + y });
        let next = dashes.after(from, to);
        prop_assert!(next.position < 16 && next.count < factor);
        prop_assert_eq!(dashes.after(from, from), Phase::default());
    }
}
