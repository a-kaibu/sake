//! BUTTON の答えの Kani の検証。

use super::answer;

#[kani::proof]
#[kani::unwind(1)]
fn user_idle_button_answers() {
    let (default, message, wparam, lparam): (bool, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    if let Some(value) = answer(default, message, wparam, lparam) {
        assert_eq!(value, if message != 0x0087 { 0 } else if default { 0x2010 } else { 0x2020 });
    }
}
