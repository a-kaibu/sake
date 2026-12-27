use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn words_come_back(words in any::<[u32; 6]>(), at in 0x1000u32..0x1100) {
        let mut env: BTreeMap<u32, u8> = (at..).take(24).map(|at| (at, 0)).collect();
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        prop_assert_eq!(write_words(&mut Guest::new(&mut env, process), Va::new(at), &words), Ok(()));
        prop_assert_eq!(read_words::<6>(&mut Guest::new(&mut env, process), Va::new(at)), Ok(words));
        prop_assert!(read_words::<7>(&mut Guest::new(&mut env, process), Va::new(at)).is_err());
    }
}
