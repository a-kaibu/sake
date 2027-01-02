//! 登録の性質。

use proptest::prelude::*;
use sake_winapi::error::WinError;
use sake_winapi::step::Answer;

use super::Sources;

proptest! {
    #[test]
    fn prop_handles_are_distinct_until_closed(count in 1_usize..20) {
        let mut sources = Sources::default();
        let mut handles = Vec::new();
        for index in 0..count {
            let (handle, first) = sources.register().expect("数がある");
            prop_assert_eq!(first, index == 0);
            prop_assert!(handle != 0 && !handles.contains(&handle));
            handles.push(handle);
        }
        for handle in &handles {
            prop_assert!(sources.is_open(*handle));
            prop_assert_eq!(sources.close(*handle), Answer::new(1));
            prop_assert!(!sources.is_open(*handle));
            prop_assert_eq!(sources.close(*handle), Answer::fail(WinError::INVALID_HANDLE, 0));
        }
    }
}
