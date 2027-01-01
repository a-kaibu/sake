//! エンジンの表。

use proptest::prelude::*;

use super::Xaudio2;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn an_empty_table_has_no_engine(engine: u32) {
        let mut audio = Xaudio2::default();
        prop_assert!(audio.instance(engine).is_none());
        prop_assert!(audio.instance_mut(engine).is_none());
    }
}
