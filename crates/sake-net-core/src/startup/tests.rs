//! `negotiate` の性質。

use super::{HIGHEST, negotiate};
use proptest::prelude::*;

proptest! {
    /// 受けるのは Windows で測った版だけで、使う版は頼んだ版と 2.2 の低い方 (主の版 0 は扱えず 2.2 と書く)。
    #[test]
    fn the_version_in_use_is_the_lower_one(requested in prop_oneof![any::<u16>(), prop::sample::select(vec![0, 0x0101, 0x0002, 0x0202, 0x0303])]) {
        let measured = [0x0000, 0x0101, 0x0002, 0x0202, 0x0303].contains(&requested);
        prop_assert_eq!(negotiate(requested).is_some(), measured);
        if let Some(negotiated) = negotiate(requested) {
            let [major, minor] = requested.to_le_bytes();
            let [top_major, top_minor] = HIGHEST.to_le_bytes();
            let lower = (major, minor) <= (top_major, top_minor);
            prop_assert_eq!(negotiated.supported, major != 0);
            prop_assert_eq!(negotiated.version, if major != 0 && lower { requested } else { HIGHEST });
        }
    }
}
