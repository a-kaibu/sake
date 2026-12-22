//! 画面の書き換えの周期の証明。

use super::{PERIOD, Refresh};

/// [`Refresh::pass`] は [`Refresh::next`] の時刻から真で、次の書き換えはその一周期の後。その前は偽で何も変えない。任意の時刻二つ。
#[kani::proof]
#[kani::unwind(1)]
fn user_refresh_pass() {
    let before = Refresh(kani::any());
    let nanos: u64 = kani::any();
    let mut after = before;
    let due = after.pass(nanos);
    assert_eq!(due, nanos >= before.next());
    if due {
        assert_eq!(u128::from(after.next()), (u128::from(nanos) + u128::from(PERIOD)).min(u128::from(u64::MAX)));
    } else {
        assert_eq!(after, before);
    }
}
