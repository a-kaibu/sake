//! メモリの量の切り詰め (`clamped`) の性質。Windows 実機との照合は guest/krkrboot.c と guest/machinfo.c の縦断試験。

use super::{LOAD, PAGE_FILE, PAGE_FILE_LIMIT, PHYSICAL, PHYSICAL_LIMIT, clamped};

/// どの量も上限を超えず、上限以下ならそのまま。sake の機械の量は Windows 実機で測った関係を満たす。
#[kani::proof]
#[kani::unwind(1)]
fn memory_status_clamps() {
    let bytes: u64 = kani::any();
    let limit: u32 = kani::any();
    let got = clamped(bytes, limit);
    assert!(got <= limit);
    assert_eq!(u64::from(got) == bytes, bytes <= u64::from(limit));
    assert!(got == limit || u64::from(got) == bytes);
    assert_eq!(clamped(PHYSICAL, PHYSICAL_LIMIT), 0x7FFF_FFFF);
    assert_eq!(clamped(PAGE_FILE, PAGE_FILE_LIMIT), 0xFFFF_FFFF);
    assert!(PAGE_FILE >= PHYSICAL && PHYSICAL % 4096 == 0 && PAGE_FILE % 4096 == 0 && LOAD <= 100);
}
