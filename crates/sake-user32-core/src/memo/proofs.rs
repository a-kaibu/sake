//! 複数行の入力欄の書式の長方形の Kani の検証。

use sake_geom::Size;

use super::format;

#[kani::proof]
#[kani::unwind(17)]
fn user_memo_format() {
    let (width, height): (i32, i32) = (kani::any(), kani::any());
    let margins: u32 = kani::any();
    if let Some([left, top, right, bottom]) = format(Size { width, height }, margins) {
        assert!(1 <= left && left < right && right < width);
        assert_eq!((top, bottom), (1, height - 1));
        assert!(top < bottom);
        assert_eq!(left, 1 + (margins & 0xFFFF).cast_signed());
        assert_eq!(width - right, 1 + (margins >> 16).cast_signed());
    } else {
        let room = i64::from(width) - 2 - i64::from(margins & 0xFFFF) - i64::from(margins >> 16);
        assert!(room <= 0 || height <= 2);
    }
    assert_eq!(format(Size { width: 466, height: 156 }, 0x0001_0003), Some([4, 1, 464, 155]));
}
