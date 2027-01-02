use core::num::NonZeroU32;

use kome::{InstanceId, ThreadId};
use proptest::prelude::*;
use sake_ordered::BTreeSet;
use sake_winapi::args::{Bool32, Number};
use sake_winapi::guest::{Guest, Va};

use super::{Redirecting, disable_redirection, enable_redirection, revert_redirection};
use crate::testing::Bytes;

const OUT: u32 = 0x2_0000;

proptest! {
    /// 返る前の状態は直前に置いた状態で、戻す・使う・止めるの順に従う。
    #[test]
    fn redirection_is_kept_per_thread(steps in proptest::collection::vec((0u8..3, any::<bool>()), 0..12)) {
        let thread = ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        let (mut off, mut memory, mut model) = (BTreeSet::default(), Bytes::default(), false);
        for (step, flag) in steps {
            let state = Redirecting { thread, off: &mut off, guest: Guest::sole(&mut memory) };
            match step {
                0 => {
                    prop_assert_eq!(disable_redirection(state, (Va::new(OUT),)).map(|answer| answer.value).ok(), Some(1));
                    prop_assert_eq!(Guest::sole(&mut memory).read::<4>(Va::new(OUT)).map(u32::from_le_bytes).ok(), Some(u32::from(model)));
                    model = true;
                }
                1 => {
                    prop_assert!(revert_redirection(state, (Number(u32::from(flag)),)).is_ok());
                    model = flag;
                }
                _ => {
                    prop_assert!(enable_redirection(state, (Bool32(u32::from(flag)),)).is_ok());
                    model = !flag;
                }
            }
            prop_assert_eq!(off.contains(&thread), model);
        }
    }
}
