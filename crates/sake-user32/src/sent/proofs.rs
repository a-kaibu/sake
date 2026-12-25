//! InSendMessageEx の答え (`in_send_ex`) の性質。受け手の手続きの中で答えることと Windows 実機との照合は guest/notify.c の縦断試験。

use super::{SenderKind, in_send_ex};

/// InSendMessageEx: 送り手が無ければ 0、SendNotifyMessageA なら 2、答えを待つ送り手なら 1 で、先に答えた後は 9 (その送り手が終わっていれば 10)。
#[kani::proof]
#[kani::unwind(1)]
fn user_in_send_ex() {
    let replied: bool = kani::any();
    assert_eq!(in_send_ex(None), 0);
    assert_eq!(in_send_ex(Some((SenderKind::Notify, replied))), 2);
    assert_eq!(in_send_ex(Some((SenderKind::Waiting, replied))), if replied { 9 } else { 1 });
    assert_eq!(in_send_ex(Some((SenderKind::Exited, replied))), if replied { 10 } else { 1 });
}
