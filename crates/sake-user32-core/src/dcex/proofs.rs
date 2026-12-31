//! `GetDCEx` の旗の証明。Windows 実機との照合は guest/dcex.c の縦断試験。

use super::{Read, read};

/// CACHE の無い旗は DC を持たず、知らない旗は扱わず、領域の使い方は一つ。任意の旗。
#[kani::proof]
#[kani::unwind(1)]
fn user_dcex_flags() {
    let flags: u32 = kani::any();
    match read(flags) {
        Read::Cached(wanted) => {
            assert!(flags & 2 != 0);
            assert_eq!(wanted.window, flags & 1 != 0);
            assert_eq!(wanted.cut.is_some(), flags & 0xC0 != 0);
        }
        Read::Uncached => assert!(flags & 2 == 0),
        Read::Unmeasured => assert!(flags & !0x0021_04FF != 0 || flags & 0xC0 == 0xC0),
    }
}
