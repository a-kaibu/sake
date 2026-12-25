//! STATIC の答えの Kani の検証。

use super::super::{Creation, Derived};
use super::{answer, created, wraps};

#[kani::proof]
#[kani::unwind(1)]
fn user_label_answers() {
    let (message, wparam, lparam): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    if let Some(value) = answer(message, wparam, lparam) {
        assert_eq!(value, match message {
            0x0087 => 0x100,
            0x0084 => 1,
            _ => 0,
        });
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn user_label_styles() {
    let creation = Creation { style: kani::any(), ex_style: kani::any(), title: kani::any() };
    let style = creation.style;
    assert_eq!(wraps(style), style & 0x1F != 0xC);
    let made = created(creation);
    assert_eq!(made.is_some(), creation.ex_style == 0 && (style == 0x4400_0180 || style == 0x4400_018C));
    assert!(matches!(made, None | Some(Derived::Static { font: 0 })));
}
