//! InSendMessageEx の答え (`in_send_ex`) の性質。受け手の手続きの中で答えることと Windows 実機との照合は guest/notify.c の縦断試験。

use super::{SenderKind, in_send_ex};

/// InSendMessageEx: 送り手が無ければ 0、SendNotifyMessageA なら ISMEX_NOTIFY、答えを待つ送り手は断る。
#[kani::proof]
#[kani::unwind(1)]
fn user_in_send_ex() {
    let innermost = match kani::any::<u8>() % 3 {
        0 => None,
        1 => Some(SenderKind::Notify),
        _ => Some(SenderKind::Waiting),
    };
    let answer = in_send_ex(innermost);
    match innermost {
        None => assert_eq!(answer, Some(0)),
        Some(SenderKind::Notify) => assert_eq!(answer, Some(2)),
        Some(SenderKind::Waiting) => assert_eq!(answer, None),
    }
}
