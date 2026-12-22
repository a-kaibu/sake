//! BSTR の置き場所の大きさの、全ての長さについての性質。

use super::{Room, block_of, byte_room, room, string_of};

/// 置き場所の大きさは 32 ビットであふれず、中身と前の語と終わりの 0 が丁度入る。全ての長さ。
#[kani::proof]
#[kani::unwind(1)]
fn oleaut_bstr_room() {
    let length: u32 = kani::any();
    match room(length) {
        Room::Fits { bytes, size } => {
            assert!(length < 0x3FFF_FFFF);
            assert_eq!(u64::from(bytes), u64::from(length) * 2);
            assert_eq!(u64::from(size), u64::from(length) * 2 + 6);
        }
        Room::Refused => assert!(length >= 0x8000_0000),
        Room::TooLong => assert!(length >= 0x3FFF_FFFF && length <= 0x7FFF_FFF0),
        Room::Unmeasured => assert!(length > 0x7FFF_FFF0 && length < 0x8000_0000),
    }
}

/// 8 バイトの境のブロックに置いた BSTR は 8 で割って 4 余り、NULL にならず、その番地からブロックへ戻れる。任意のブロック。
#[kani::proof]
#[kani::unwind(1)]
fn oleaut_bstr_block() {
    let block: u32 = kani::any();
    kani::assume(block % 8 == 0);
    let string = string_of(block);
    assert_eq!(string % 8, 4);
    assert_eq!(block_of(string), Some(block));
    assert_eq!(block_of(0), None);
}

/// 置き場所の大きさは 32 ビットであふれず、中身と前の語と終わりの 0 が丁度入る。UTF-16 の単位の長さの置き場所とも合う。全てのバイトの長さ。
#[kani::proof]
#[kani::unwind(1)]
fn oleaut_bstr_byte_room() {
    let bytes: u32 = kani::any();
    match byte_room(bytes) {
        Some(size) => assert_eq!(u64::from(size), u64::from(bytes) + 6),
        None => assert!(bytes > 0xFFFF_FFEA),
    }
    let units: u32 = kani::any();
    if let Room::Fits { bytes, size } = room(units) {
        assert_eq!(byte_room(bytes), Some(size));
    }
}
