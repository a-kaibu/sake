//! メッセージの列と待ちの検査。

/// 別のスレッドへ送れるメッセージ: 同じプロセスならどの番号も、別のプロセスなら WM_USER 以上だけ (システムのメッセージは
/// Windows が中身を写すので扱わない)。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn user_cross_process_message() {
    let message: u32 = kani::any();
    let same: bool = kani::any();
    let sendable = crate::sent::sendable(message, same);
    assert!(sendable == (same || message >= 0x400));
}

/// 新しい入力の答えは、WaitMessage がいつも TRUE、MsgWaitForMultipleObjects が対象の数。任意の数。
#[kani::proof]
#[kani::unwind(1)]
fn user_wait_message_answer() {
    use crate::msgwait::Caller;
    let count: u32 = kani::any();
    assert_eq!(Caller::WaitMessage.input(count), 1);
    assert_eq!(Caller::MsgWait.input(count), count);
}

/// 任意の印と任意の待つ種類: 解けるのは、同じ種類のビットがあるときだけ (送られたメッセージの 0x40 も同じ)。
#[kani::proof]
#[kani::unwind(1)]
fn user_msgwait_masks() {
    let (fresh, mask, bit): (u32, u32, u32) = kani::any();
    kani::assume(bit < 32);
    let wakes = crate::msgwait::wakes(fresh, mask);
    if fresh >> bit & 1 == 1 && mask >> bit & 1 == 1 {
        assert!(wakes);
    }
    if fresh == 1 << bit && mask >> bit & 1 == 0 {
        assert!(!wakes);
    }
    assert!(!crate::msgwait::wakes(0, mask));
}
