//! 字の跡の性質の試験。

use super::bytes_trace;
use crate::state::Trace;
use proptest::prelude::*;

proptest! {
    /// ASCII だけのバイトは跡が残り、他は跡が決まらないこと。
    #[test]
    fn only_ascii_bytes_keep_the_trace(bytes in proptest::collection::vec(any::<u8>(), 0..16)) {
        let ascii = bytes.iter().all(|byte| *byte < 0x80);
        prop_assert_eq!(bytes_trace(&bytes), if ascii { Trace::Kept } else { Trace::Unsettled });
    }
}
