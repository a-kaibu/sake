//! NT ハンドルの権利の性質。

use proptest::prelude::*;

use super::{GENERIC_ALL, GENERIC_WRITE, READ, WRITE, opens_by_handle, opens_by_name};

proptest! {
    /// 測った組だけに答え、ハンドルは総称の権利を持てば開け、名前は書き込みだけの求めを通さない。
    #[test]
    fn handle_rights_follow_the_measured_table(access in prop_oneof![any::<u32>(), prop::sample::select(vec![0, READ, WRITE, READ | WRITE, 0x10, READ | 0x10, GENERIC_ALL, GENERIC_WRITE, READ | GENERIC_WRITE])]) {
        let generic = access & (READ | GENERIC_WRITE | GENERIC_ALL) != 0;
        prop_assert!(opens_by_handle(access).is_none_or(|opens| opens == generic));
        prop_assert!(opens_by_name(access).is_none_or(|opens| !opens || access & (READ | GENERIC_ALL) != 0));
    }
}
