use super::{list_message, themed_progress};

/// 一覧と棒の番号は重ならず、どちらも `WM_USER` の前後の決まった範囲にある。
#[kani::proof]
fn user_control_numbers() {
    let message: u32 = kani::any();
    assert!(!(list_message(message) && themed_progress(message)));
    assert!(!list_message(message) || (0x0143..=0x014E).contains(&message));
    assert!(!themed_progress(message) || (0x0113..=0x0411).contains(&message));
}
