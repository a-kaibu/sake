//! 置き場所の分け方の Kani の証明。

use super::{Room, room};

/// 中身のバイトの数は 32 ビットであふれず長さの 2 倍。全ての長さ。
#[kani::proof]
#[kani::unwind(1)]
fn oleaut_bstr_room() {
    let length: u32 = kani::any();
    match room(length) {
        Room::Fits { bytes } => {
            assert!(length < 0x3FFF_FFFF);
            assert_eq!(u64::from(bytes), u64::from(length) * 2);
        }
        Room::Refused => assert!(length >= 0x8000_0000),
        Room::TooLong => assert!(length >= 0x3FFF_FFFF && length <= 0x7FFF_FFF0),
        Room::Unmeasured => assert!(length > 0x7FFF_FFF0 && length < 0x8000_0000),
    }
}
