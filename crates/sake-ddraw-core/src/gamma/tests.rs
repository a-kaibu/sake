//! 明るさを変えない表の試験。

use super::*;
use proptest::prelude::*;

proptest! {
    #[test]
    fn ddraw_identity_ramps_hold_three_tables(at in 0..RAMP_LEN) {
        let table = identity();
        let at = usize::try_from(at).unwrap();
        prop_assert_eq!(table.len(), 0x600);
        // 一つの表は 256 語で、赤・緑・青は同じ。
        prop_assert_eq!(table.get(at), table.get(at.rem_euclid(0x200)));
    }
}
