//! GetVersionExA の OSVERSIONINFOEXA の後ろの欄 (`ex_tail`) の値。Windows 実機との照合は guest/versionex.c の縦断試験。

use super::ex_tail;

/// サービスパック 0.0、wSuiteMask 0x300、wProductType 1、wReserved 0。
#[kani::proof]
#[kani::unwind(1)]
fn version_ex_tail() {
    let tail = ex_tail();
    assert_eq!(u16::from_le_bytes([tail[0], tail[1]]), 0);
    assert_eq!(u16::from_le_bytes([tail[2], tail[3]]), 0);
    assert_eq!(u16::from_le_bytes([tail[4], tail[5]]), 0x300);
    assert_eq!(tail[6], 1);
    assert_eq!(tail[7], 0);
}
