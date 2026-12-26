//! 通し番号の GUID の性質。

use proptest::prelude::*;

use super::guid;

proptest! {
    /// どの番号でも版 4 と RFC 4122 の変種で、番号が違えば違う。
    #[test]
    fn guids_are_version_4_and_differ(serial in any::<u64>(), other in any::<u64>()) {
        let bytes = guid(serial);
        prop_assert_eq!(bytes.get(7).map(|byte| byte >> 4), Some(4));
        prop_assert_eq!(bytes.get(8).map(|byte| byte >> 6), Some(2));
        prop_assert_eq!(guid(other) == bytes, other == serial);
    }
}
