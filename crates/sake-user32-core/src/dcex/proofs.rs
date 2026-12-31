//! `GetDCEx` の旗の証明。Windows 実機との照合は guest/dcex.c の縦断試験。

use super::{Read, read, shift};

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

/// ずれは左上を原点に移す。任意の左上。
#[kani::proof]
#[kani::unwind(1)]
fn user_dcex_shift() {
    let (x, y): (i32, i32) = kani::any();
    let by = shift(sake_geom::Point { x, y });
    assert_eq!((by.x + i64::from(x), by.y + i64::from(y)), (0, 0));
}
