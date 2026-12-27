//! 書式の長方形と文字の送りの証明。

use sake_geom::Size;

use super::{Ends, format, scrolled};

#[kani::proof]
#[kani::unwind(17)]
fn user_field_format() {
    let (width, height, cell): (i32, i32, i32) = (kani::any(), kani::any(), kani::any());
    let margins: u32 = kani::any();
    if let Some([left, top, right, bottom]) = format(Size { width, height }, margins, cell) {
        assert!(1 <= left && left < right && right < width);
        assert!(0 <= top && top < bottom && bottom <= height);
        assert_eq!(left, 1 + (margins & 0xFFFF).cast_signed());
        assert_eq!(width - right, 1 + (margins >> 16).cast_signed());
        assert_eq!(bottom - top, cell.min(height));
        assert_eq!(top == 1, i64::from(cell) + 2 <= i64::from(height));
    }
    assert_eq!(format(Size { width: 0x17F, height: 0x10 }, 0, 18), Some([1, 0, 0x17E, 0x10]));
    assert_eq!(format(Size { width: 0x17F, height: 0x10 }, 0x0001_0001, 12), Some([2, 1, 0x17D, 13]));
    assert_eq!(format(Size { width: 0x17F, height: 0x10 }, 0, 12), Some([1, 1, 0x17E, 13]));
}

#[kani::proof]
#[kani::unwind(1)]
fn user_field_scroll() {
    let (end, right): (i32, i32) = (kani::any(), kani::any());
    match scrolled(Ends { text: end, room: right }) {
        Some((sent, caret)) => {
            assert!(end >= 0 && right > 0 && caret >= 0 && caret < right);
            assert_eq!(sent == 0, end <= right);
            assert!(sent == 0 || end - i32::from(sent) == right);
            assert!(caret == end - i32::from(sent) || (caret == right - 1 && end >= right));
        }
        None => assert!(end < 0 || right <= 0 || i64::from(end) - i64::from(right) > 0xFFFF),
    }
}
