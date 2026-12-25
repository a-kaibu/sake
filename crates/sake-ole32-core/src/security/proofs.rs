//! `CoInitializeSecurity` の引数の確かめと状態の性質。Windows 実機との照合は guest/comerrs.c の縦断試験。

use super::{Answer, E_INVALIDARG, Request, S_OK, Security, TOO_LATE};

fn any_request() -> Request {
    Request { count: kani::any(), level: kani::any(), impersonation: kani::any(), capabilities: kani::any(), reserved: kani::any() }
}

/// 受け付ける引数は、段と口の数の範囲の中で、知らない旗と予約の引数を持たない。
#[kani::proof]
#[kani::unwind(1)]
fn security_valid() {
    let request = any_request();
    if request.valid() {
        assert!(!request.reserved && request.level < 7 && (1..5).contains(&request.impersonation));
        assert!(request.count == -1 || request.count == 0);
        assert_eq!(request.capabilities & 0xFFFF_8C80, 0);
    }
    let plain = Request { count: -1, level: kani::any(), impersonation: kani::any(), capabilities: 0, reserved: false };
    assert_eq!(plain.valid(), plain.level < 7 && (1..5).contains(&plain.impersonation));
}

/// 決めるのは一度だけで、戻せばまた決められる。
#[kani::proof]
#[kani::unwind(1)]
fn security_answer() {
    let mut state = Security::default();
    let (first, second) = (any_request(), any_request());
    let Answer { result, last_error } = state.initialize(first);
    assert_eq!(result, if first.valid() { S_OK } else { E_INVALIDARG });
    assert!(last_error.is_some());
    let later = state.initialize(second);
    let expected = match (first.valid(), second.valid()) {
        (_, false) => E_INVALIDARG,
        (true, true) => TOO_LATE,
        (false, true) => S_OK,
    };
    assert_eq!(later.result, expected);
    state.end();
    assert_eq!(state, Security::default());
}
