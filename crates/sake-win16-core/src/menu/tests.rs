//! ChangeMenu の旗の試験。

use proptest::prelude::*;

use super::*;

proptest! {
    /// 操作は一つに決まり、残りの旗に操作のビットは無く、他のビットは変わらない。
    #[test]
    fn one_operation_comes_out_of_the_flags(flags: u32, chosen in prop::sample::subsequence(vec![(DELETE, Change::Delete), (REMOVE, Change::Remove), (APPEND, Change::Append), (CHANGE, Change::Modify)], 0..=4)) {
        let all = DELETE | REMOVE | APPEND | CHANGE;
        let plain = flags & !all;
        let bits = chosen.iter().fold(plain, |bits, (bit, _)| bits | bit);
        let first = chosen.first().map_or(Change::Insert, |(_, change)| *change);
        prop_assert_eq!(Change::of(bits), (first, plain));
    }
}
