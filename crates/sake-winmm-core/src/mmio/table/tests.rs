//! mmio の状態の性質。

use proptest::prelude::*;

use super::{Hmmio, Mmio, Opened};
use crate::mmio::want::Device;
use crate::mmio::{File, INFO_WORDS, MmioCase};

proptest! {
    /// 初めての印は一度だけ立つ。
    #[test]
    fn prop_only_the_first_call_is_first(asks in proptest::collection::vec(any::<bool>(), 1..8)) {
        let mut mmio = Mmio::default();
        let (mut used, mut raised) = (false, false);
        for raise in asks {
            if raise {
                prop_assert_eq!(mmio.first_raise(), !raised);
                raised = true;
            } else {
                prop_assert_eq!(mmio.first_use(), !used);
                used = true;
            }
        }
    }

    /// 渡した番号は閉じるまで見つかり、閉じた後と NULL は無く、渡していない番号は拒む。
    #[test]
    fn prop_handles_are_found_until_closed(count in 1_usize..5, flags: u32) {
        let mut mmio = Mmio::default();
        let mut words = [0; INFO_WORDS];
        words[0] = flags;
        let opened = Opened { file: File::from_words(words), device: Device::Memory };
        for _ in 0..count {
            let handle = mmio.issue().unwrap();
            prop_assert_eq!(mmio.opened(handle), Ok(None));
            mmio.keep(handle, opened);
            prop_assert_eq!(mmio.opened(handle), Ok(Some(opened)));
            mmio.forget(handle);
            prop_assert_eq!(mmio.opened(handle), Ok(None));
            prop_assert_eq!(mmio.opened(Hmmio(handle.0.wrapping_add(1))), Err(MmioCase::UnopenedMmio));
        }
        prop_assert_eq!(mmio.opened(Hmmio(0)), Ok(None));
    }
}
