//! 読む位置の試験。

use super::Cursor;

#[test]
fn fields_are_little_endian_and_in_order() {
    let data = [9, 0x34, 0x12, 0x78, 0x56, 0x34, 0x12, 2, b'N', b'E', 7, 8];
    let mut cursor = Cursor::at(&data, 1).unwrap();
    assert_eq!(cursor.word(), Some(0x1234));
    assert_eq!(cursor.double(), Some(0x1234_5678));
    assert_eq!(cursor.counted(), Some(&b"NE"[..]));
    assert_eq!(cursor.byte(), Some(7));
    // 足りない読み取りは動かない。
    assert_eq!(cursor.word(), None);
    assert_eq!(cursor.double(), None);
    assert_eq!(cursor.bytes(2), None);
    assert_eq!(cursor.bytes(1), Some(&[8][..]));
    assert_eq!(cursor.byte(), None);
    assert!(Cursor::at(&data, data.len()).is_some());
    assert!(Cursor::at(&data, data.len() + 1).is_none());
}
