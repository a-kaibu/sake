//! メッセージの列と待ちの検査。

/// 別のスレッドへ送れるメッセージ: 同じプロセスならどの番号も、別のプロセスなら WM_USER 以上だけ (システムのメッセージは
/// Windows が中身を写すので扱わない)。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn user_cross_process_message() {
    let message: u32 = kani::any();
    let same: bool = kani::any();
    let sendable = crate::win::user32::sent::sendable(message, same);
    assert!(sendable == (same || message >= 0x400));
}

/// 送られたメッセージの送り手の積み重ね: 三回までの積む・答える・降ろすのどの並びでも、降ろせるのは一番内側の送り手だけで、
/// 断れば何も変えず、先に答えられるのは一番内側の送り手へ一度だけ。`InSendMessage` (`active`) は降ろしていない送り手があるときだけ真。
#[kani::proof]
#[kani::unwind(5)]
fn user_replies_nest() {
    let mut replies = crate::win::user32::queue::Replies::<u8>::new();
    let mut model: [(u8, bool); 3] = [(0, false); 3];
    let mut depth = 0usize;
    assert!(!replies.active());
    for _ in 0..3 {
        let sender: u8 = kani::any();
        let top = depth.checked_sub(1);
        match kani::any::<u8>() % 3 {
            0 => {
                replies.begin(sender);
                model[depth] = (sender, false);
                depth += 1;
            }
            1 => {
                let expected = match top {
                    Some(at) if !model[at].1 => Some(model[at].0),
                    _ => None,
                };
                assert!(replies.reply() == expected);
                if let Some(at) = top {
                    model[at].1 = true;
                }
            }
            _ => {
                let expected = match top {
                    Some(at) if model[at].0 == sender => Some(model[at].1),
                    _ => None,
                };
                assert!(replies.end(sender) == expected);
                if expected.is_some() {
                    depth -= 1;
                }
            }
        }
        assert!(replies.senders() == &model[..depth]);
        assert!(replies.active() == (depth > 0));
        assert!(replies.innermost() == depth.checked_sub(1).map(|at| model[at]));
    }
}

/// 期限の後に見たタイマの次の時刻: 見た時刻より後で一周期以内の、期限から周期の倍数の時刻。
#[kani::proof]
#[kani::unwind(1)]
fn user_timer_fires_again() {
    use crate::win::user32::timers::following;
    use kome::Instant;
    let (due, late, period): (u8, u8, u8) = kani::any();
    let Some(period) = core::num::NonZeroU64::new(u64::from(period)) else { return };
    let (due, looked) = (u64::from(due), u64::from(due) + u64::from(late));
    let next = following(Instant::from_nanos(due), period, Instant::from_nanos(looked)).nanos();
    assert!(next > looked && next - looked <= period.get());
    assert_eq!((next - due) % period.get(), 0);
}

/// 新しい入力の答えは、WaitMessage がいつも TRUE、MsgWaitForMultipleObjects が対象の数。任意の数。
#[kani::proof]
#[kani::unwind(1)]
fn user_wait_message_answer() {
    use crate::win::user32::msgwait::Caller;
    let count: u32 = kani::any();
    assert_eq!(Caller::WaitMessage.input(count), 1);
    assert_eq!(Caller::MsgWait.input(count), count);
}

/// 任意の印と任意の待つ種類: 解けるのは、同じ種類のビットがあるか、送られたメッセージ (0x40) があるときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_msgwait_masks() {
    let (fresh, mask, bit): (u32, u32, u32) = kani::any();
    kani::assume(bit < 32);
    let wakes = crate::win::user32::msgwait::wakes(fresh, mask);
    if fresh >> bit & 1 == 1 && (mask >> bit & 1 == 1 || bit == 6) {
        assert!(wakes);
    }
    if fresh == 1 << bit && mask >> bit & 1 == 0 && bit != 6 {
        assert!(!wakes);
    }
    assert!(!crate::win::user32::msgwait::wakes(0, mask));
}
