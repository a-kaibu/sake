//! 進み具合の棒の、状態に依らないメッセージの答えの Kani の検証。

use super::answer;

#[kani::proof]
#[kani::unwind(1)]
fn user_bar_answers() {
    let (message, wparam): (u32, u32) = (kani::any(), kani::any());
    if let Some(value) = answer(message, wparam) {
        assert!(message != 0x0410 || wparam != 2 && wparam != 3);
        assert_eq!(value, u32::from(message == 0x0411 || message == 0x0014 || message == 0x0410 && wparam == 1));
    }
}
