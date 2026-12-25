//! GetTokenInformation の答えの Kani の検証。

use super::{Answer, ELEVATION, ELEVATION_TYPE, INTEGRITY_LEVEL, TOKEN_QUERY, label_words, token_answer};

/// TOKEN_QUERY のある権利で、昇格の種類は 3 (上げたプロセスは 2)・昇格したかは 0 (上げたプロセスは 1)、4 未満の大きさは Short。
/// 整合性の水準は 0x2000 (上げたプロセスは 0x3000)、20 未満の大きさは Short。他は拒む。
#[kani::proof]
#[kani::unwind(2)]
fn advapi_token_answer() {
    let access: u32 = kani::any();
    let class: u32 = kani::any();
    let length: u32 = kani::any();
    let elevated: bool = kani::any();
    let got = token_answer(access, class, length, elevated);
    if access & TOKEN_QUERY == 0 || !matches!(class, ELEVATION_TYPE | ELEVATION | INTEGRITY_LEVEL) {
        assert!(got.is_none());
    } else if class == INTEGRITY_LEVEL {
        let level = if elevated { 0x3000 } else { 0x2000 };
        assert!(got == Some(if length < 20 { Answer::Short(20) } else { Answer::Label(level) }));
    } else if length < 4 {
        assert!(got == Some(Answer::Short(4)));
    } else {
        let value = match (class == ELEVATION_TYPE, elevated) {
            (true, false) => 3,
            (true, true) => 2,
            (false, false) => 0,
            (false, true) => 1,
        };
        assert!(got == Some(Answer::Value(value)));
    }
}

/// どの置き場と水準でも、SID の番地は置き場の 8 バイト先で、SID は版 1・部分 1 つ・権限 16 (S-1-16-水準)。
#[kani::proof]
#[kani::unwind(1)]
fn advapi_token_label() {
    let buffer: u32 = kani::any();
    let level: u32 = kani::any();
    let [sid, attributes, head, tail, part] = label_words(buffer, level);
    assert_eq!(sid.wrapping_sub(buffer), 8);
    assert_eq!(attributes, 0x60);
    assert_eq!((head & 0xFF, head >> 8 & 0xFF, head >> 16), (1, 1, 0));
    assert_eq!(tail.swap_bytes(), 16);
    assert_eq!(part, level);
}
