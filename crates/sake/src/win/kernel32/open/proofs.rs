//! CreateFile の扱う属性と旗 (`plain_attributes`) の性質。開いた答えと Windows 実機との照合は guest/sysmisc.c の
//! hint.* と guest/widefiles.c の縦断試験。

use super::plain_attributes;

/// 扱うのは 0 と、FILE_ATTRIBUTE_NORMAL・FILE_FLAG_SEQUENTIAL_SCAN・FILE_FLAG_RANDOM_ACCESS だけを組み合わせた旗。
#[kani::proof]
#[kani::unwind(1)]
fn create_file_hint_flags() {
    let flags: u32 = kani::any();
    assert_eq!(plain_attributes(flags), flags & !(0x80 | 0x0800_0000 | 0x1000_0000) == 0);
    assert!(plain_attributes(0) && plain_attributes(0x80) && plain_attributes(0x0800_0000));
    assert!(!plain_attributes(0x4000_0000) && !plain_attributes(0x2));
}
