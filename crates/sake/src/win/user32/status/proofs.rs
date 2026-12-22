//! GetQueueStatus の旗の受け方の性質。Windows 実機との照合は guest/rawinput.c・guest/rawmsg.c の縦断試験。

use super::accepted;

/// 全ての旗で: 受けるのは測った種類だけ (0 も)、偽になるのは Windows に無い上のビットがあるときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_queue_status_flags() {
    let flags: u32 = kani::any();
    match accepted(flags) {
        Ok(true) => assert!(flags & !0x050F == 0),
        Ok(false) => assert!(flags >= 0x2000),
        Err(_) => assert!(flags < 0x2000 && flags & !0x050F != 0),
    }
}

/// 付け足しの値を替えると、前の値を返して新しい値が残る。
#[kani::proof]
#[kani::unwind(1)]
fn user_message_extra() {
    let (before, value): (u32, u32) = (kani::any(), kani::any());
    let mut extra = before;
    assert_eq!(super::exchange(&mut extra, value), before);
    assert_eq!(extra, value);
}
