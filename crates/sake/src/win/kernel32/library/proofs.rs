//! アドレスから引く、参照数を変えないモジュール検索の結果。

use super::{WinError, address_module_reply};

#[kani::proof]
#[kani::unwind(1)]
fn address_module_reply_is_bounded_to_no_refcount() {
    let flags: u32 = kani::any();
    let address: u32 = kani::any();
    let base: u32 = kani::any();
    let found: bool = kani::any();
    let result = address_module_reply(flags, address, found.then_some(base));
    if flags != 6 || address == 0 {
        assert!(result.is_none());
    } else if found {
        assert_eq!(result, Some((base, None)));
    } else {
        assert_eq!(result, Some((0, Some(WinError::code::<126>()))));
    }
}
