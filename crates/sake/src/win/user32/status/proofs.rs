//! GetQueueStatus の旗の受け方の性質。Windows 実機との照合は guest/sendwait.c の縦断試験。

use super::accepted;

/// 全ての旗で: 受けるのは測った種類だけ (0 も)、偽になるのは Windows に無い上のビットがあるときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_queue_status_flags() {
    let flags: u32 = kani::any();
    match accepted(flags) {
        Ok(true) => assert!(flags & !0x010F == 0),
        Ok(false) => assert!(flags >= 0x2000),
        Err(_) => assert!(flags < 0x2000 && flags & !0x010F != 0),
    }
}
