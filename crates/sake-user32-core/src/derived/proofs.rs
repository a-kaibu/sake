//! BUTTON の様式の Kani の検証。

use super::Restyle;

#[kani::proof]
#[kani::unwind(1)]
fn user_button_restyled() {
    let (style, wparam, lparam): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let expected = match (style & 0xFFFF, wparam, lparam) {
        (0, 1, 1) | (1, 0, 1) => Some(style - (style & 0xFFFF) + wparam),
        _ => None,
    };
    assert_eq!(Restyle { style, wparam, lparam }.restyled(), expected);
}
