//! GetTokenInformation の答えの Kani の検証。

use super::{Answer, ELEVATION, ELEVATION_TYPE, TOKEN_QUERY, token_answer};

/// TOKEN_QUERY のある権利で、昇格の種類は 3 (上げたプロセスは 2)・昇格したかは 0 (上げたプロセスは 1)、4 未満の大きさは Short。他は拒む。
#[kani::proof]
#[kani::unwind(2)]
fn advapi_token_answer() {
    let access: u32 = kani::any();
    let class: u32 = kani::any();
    let length: u32 = kani::any();
    let elevated: bool = kani::any();
    let got = token_answer(access, class, length, elevated);
    if access & TOKEN_QUERY == 0 || (class != ELEVATION_TYPE && class != ELEVATION) {
        assert!(got.is_none());
    } else if length < 4 {
        assert!(got == Some(Answer::Short));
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
