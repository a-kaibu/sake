//! 画面の設定の一覧の性質。

use super::{Listing, Unmeasured, descriptions, listing, written};
use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, any, prop_assert_eq, proptest};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 答える数は書いた数で、全て書けたときだけ足りたと答える。
    #[test]
    fn the_count_is_what_was_written(total in 0u32..40, room in proptest::option::of(0u32..40)) {
        prop_assert_eq!(written(total, room), (room.map_or(total, |room| room.min(total)), room.is_none_or(|room| room >= total)));
    }

    /// 設定は大きさの順に並び、大きさの他は全て同じ。
    #[test]
    fn modes_differ_only_in_size(sizes in vec((any::<u32>(), any::<u32>()), 0..20), rate in any::<u32>(), format in any::<u32>()) {
        let modes = descriptions(&sizes, rate, format);
        prop_assert_eq!(modes.iter().map(|mode| (mode[0], mode[1])).collect::<Vec<_>>(), sizes);
        prop_assert_eq!(modes.iter().find(|mode| mode[2..] != [rate, 1, format, 1, 0]), None);
    }
}

/// 旗を形より先に調べる。
#[test]
fn flags_come_before_the_format() {
    assert_eq!([listing(28, 0), listing(28, 3), listing(28, 8), listing(28, 4), listing(0, 0)], [Ok(Listing::Full), Ok(Listing::Full), Ok(Listing::Full), Ok(Listing::Invalid), Ok(Listing::Empty)]);
    assert_eq!([listing(1, 4), listing(1, 5), listing(1, 0), listing(28, 9)], [Ok(Listing::Invalid), Err(Unmeasured::Flags), Err(Unmeasured::Format), Err(Unmeasured::Flags)]);
}
