//! 待機可能タイマの、期限から通知する時計の割り込みへの切り上げ (`expiry_nanos`) と、答えの性質。Windows 実機との照合は
//! guest/waittimer.c の縦断試験。

use crate::waitable::cancel_reply;
use sake::win::api::TRUE;

/// CancelWaitableTimer は動いていたタイマにも止まっていたタイマにも TRUE を返す。
#[kani::proof]
#[kani::unwind(1)]
fn waitable_cancel_reply() {
    let armed: bool = kani::any();
    assert_eq!(cancel_reply(armed), TRUE);
}
