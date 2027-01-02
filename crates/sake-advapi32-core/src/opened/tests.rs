//! 表の性質。

use proptest::prelude::*;
use sake_winapi::error::WinError;
use sake_winapi::step::Answer;

use super::Opened;

proptest! {
    #[test]
    fn prop_handles_are_distinct_until_closed(first in 1_u32..0x100_0000, count in 1_usize..20) {
        let mut opened = Opened::default();
        let handles: Vec<(u32, bool)> = (0..count).map(|_| opened.add(first).expect("尽きない")).collect();
        for (at, (handle, earliest)) in handles.iter().enumerate() {
            prop_assert!(!handles.iter().take(at).any(|(other, _)| other == handle));
            prop_assert_eq!(*earliest, at == 0);
            prop_assert!(opened.is_open(*handle));
        }
        for (handle, _) in handles {
            prop_assert_eq!(opened.close(handle), Answer::new(1));
            prop_assert!(!opened.is_open(handle));
            prop_assert_eq!(opened.close(handle), Answer::fail(WinError::INVALID_HANDLE, 0));
        }
    }
}
