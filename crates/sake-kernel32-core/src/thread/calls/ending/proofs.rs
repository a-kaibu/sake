//! 終了コードの答えの性質。

use super::reported;

/// 終えたプロセスとスレッドはその終了コード、動いていれば STILL_ACTIVE (0x103)。任意の終了コード。
#[kani::proof]
#[kani::unwind(1)]
fn reported_exit_codes() {
    let code: u32 = kani::any();
    assert!(reported(Some(code)) == code);
    assert!(reported(None) == 0x103);
}
