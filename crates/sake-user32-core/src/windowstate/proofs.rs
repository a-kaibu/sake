use super::iconic_answer;

/// IsIconic: 様式の WS_MINIMIZE だけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn user_iconic_style() {
    let style: u32 = kani::any();
    assert_eq!(iconic_answer(style), (style >> 29) & 1);
}
