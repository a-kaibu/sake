//! 終了コードの答えの性質。

use crate::child::reported_exit_code;

/// 終えたプロセスとスレッドはその終了コード、動いていれば STILL_ACTIVE (0x103)。任意の終了コード。
#[kani::proof]
#[kani::unwind(1)]
fn child_reported_exit_code() {
    let code: u32 = kani::any();
    assert!(reported_exit_code(Some(code)) == code);
    assert!(reported_exit_code(None) == 0x103);
}
