//! 空の LISTBOX の答えと棒の Kani の検証。

use super::{answer, without_bar};

#[kani::proof]
#[kani::unwind(1)]
fn user_empty_list_bars() {
    let style: u32 = kani::any();
    match without_bar(style) {
        Some(less) => assert!(less == style & !0x0020_0000 && style & 0x0020_0000 != 0 || less == style & !0x0010_0000 && style & 0x0030_0000 == 0x0010_0000),
        None => assert_eq!(style & 0x0030_0000, 0),
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn user_empty_list_answers() {
    let (message, wparam, lparam): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    if let Some(value) = answer(message, wparam, lparam) {
        assert_eq!(value, match message { 0x0001 => 1, 0x0087 => 0x81, _ => 0 });
        assert!(message < 0x0091 || message == 0x00B1 || wparam == 0 && lparam == 0);
    }
}
