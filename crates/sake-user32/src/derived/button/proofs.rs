//! BUTTON の答えの Kani の検証。

use super::{answer, default, restyled};

#[kani::proof]
#[kani::unwind(1)]
fn user_idle_button_answers() {
    let (default, message, wparam, lparam): (bool, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    if let Some(value) = answer(default, message, wparam, lparam) {
        assert_eq!(value, match message {
            0x0087 if default => 0x2010,
            0x0087 => 0x2020,
            0x0084 => 1,
            _ => 0,
        });
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn user_button_restyled() {
    let (style, wparam, lparam): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    assert_eq!(default(style), style % 2 == 1);
    let expected = match (style & 0xFFFF, wparam, lparam) {
        (0, 1, 1) | (1, 0, 1) => Some(style - (style & 0xFFFF) + wparam),
        _ => None,
    };
    assert_eq!(restyled(style, wparam, lparam), expected);
}
