//! 割り当てを置いてから、グループの割り当てを問う。

use proptest::prelude::*;
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::AffinityMask;
use sake_winapi::step::Answer;

use super::super::placing::set_thread_affinity_mask;
use super::super::tests::state;
use super::{Grouped as _, get_thread_group_affinity};
use crate::thread::access::CURRENT_THREAD;
use crate::word::{FALSE, TRUE};

proptest! {
    /// 置いた割り当てがグループ 0 の割り当てとして読める。無いハンドルは ERROR_INVALID_HANDLE。
    #[test]
    fn the_group_is_the_first(mask in 1_u64..4) {
        let mut state = state();
        set_thread_affinity_mask(&mut state, (CURRENT_THREAD, AffinityMask(mask)))?;
        let out = Va::new(0x1000);
        state.guest().write(out, &[0x55; 12])?;
        prop_assert_eq!(get_thread_group_affinity(&mut state, (CURRENT_THREAD, out))?, Answer::new(TRUE));
        let [read, group, reserved] = state.guest().words::<3>(out)?;
        prop_assert_eq!((u64::from(read), group, reserved), (mask, 0, 0));
        prop_assert_eq!(get_thread_group_affinity(&mut state, (Handle(0x40), out))?, Answer::fail(WinError::INVALID_HANDLE, FALSE));
    }
}
