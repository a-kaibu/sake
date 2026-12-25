//! BSTR の置き場所の大きさの、全ての長さについての性質。

use super::{Room, byte_room, room};

/// 置き場所の大きさは 32 ビットであふれず、中身と前の語と終わりの 0 が丁度入り、バイトの長さから求めた大きさと合う。全ての長さ。
#[kani::proof]
#[kani::unwind(1)]
fn oleaut_bstr_room() {
    let length: u32 = kani::any();
    match room(length) {
        Room::Fits { bytes, size } => {
            assert!(length < 0x3FFF_FFFF);
            assert_eq!(u64::from(bytes), u64::from(length) * 2);
            assert_eq!(u64::from(size), u64::from(length) * 2 + 6);
            assert_eq!(byte_room(bytes), Some(size));
        }
        Room::Refused => assert!(length >= 0x8000_0000),
        Room::TooLong => assert!(length >= 0x3FFF_FFFF && length <= 0x7FFF_FFF0),
        Room::Unmeasured => assert!(length > 0x7FFF_FFF0 && length < 0x8000_0000),
    }
}
