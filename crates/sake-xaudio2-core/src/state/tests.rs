//! エンジンの表。

use kome::{InstanceId, ThreadId};
use proptest::prelude::*;

use super::Xaudio2;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn a_thread_that_ends_forgets_its_wait(engine: u32) {
        let thread = ThreadId::saved(1, core::num::NonZeroU32::MIN, InstanceId::new(1));
        let mut audio: Xaudio2<u8> = Xaudio2::default();
        audio.building.insert(thread, 1);
        audio.forget_wait(thread);
        prop_assert!(audio.building.is_empty());
        prop_assert!(audio.instance(engine).is_none());
        prop_assert!(audio.instance_mut(engine).is_none());
    }
}
