//! STATIC の答えの Kani の検証。

use super::answer;

#[kani::proof]
#[kani::unwind(1)]
fn user_label_answers() {
    let (message, wparam, lparam): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    if let Some(value) = answer(message, wparam, lparam) {
        assert_eq!(value, if message == 0x0087 { 0x100 } else { 0 });
    }
}
