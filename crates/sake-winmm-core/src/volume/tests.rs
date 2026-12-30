//! 音の大きさの性質。

use proptest::prelude::*;
use sake_winapi::error::WinError;

use super::{Loudness, Volume};

proptest! {
    /// ホストへ渡すのは、大きさが前と違うときだけで、渡すのは新しい大きさ。
    #[test]
    fn prop_the_volume_is_told_once_per_change(words in proptest::collection::vec(prop_oneof![Just(u32::MAX), Just(0_u32), any::<u32>()], 1..8)) {
        let mut loudness = Loudness::default();
        let mut before = u32::MAX;
        for word in words {
            let told = loudness.change(Volume::of(word));
            prop_assert_eq!(told.map(|louder| louder.0.word()), (word != before).then_some(word));
            prop_assert_eq!(loudness.volume().word(), word);
            prop_assert_eq!([loudness.volume().left(), loudness.volume().right()].map(u32::from).iter().max().copied(), Some(u32::from(loudness.volume().loudest())));
            before = word;
        }
    }

    /// 装置を開いている間の成功で最後のエラーを 0 にするのは初めの一回だけで、全て閉じればまた 0 にする。
    #[test]
    fn prop_only_the_first_success_clears_the_error(steps in proptest::collection::vec((any::<bool>(), any::<bool>()), 1..10)) {
        let mut loudness = Loudness::default();
        let mut reached = false;
        for (open, closes) in steps {
            if closes {
                loudness.all_closed();
                reached = false;
            }
            let cleared = loudness.succeeded(open);
            prop_assert_eq!(cleared, (!(open && reached)).then_some(WinError::SUCCESS));
            reached = open;
        }
    }
}
