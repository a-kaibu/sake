//! メッセージの列と待ちの検査。

use crate::win::user32::{Filter, Hwnd, Target};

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

/// 送られたメッセージの送り手の積み重ね: 三回までの積む・降ろすのどの並びでも、降ろせるのは一番内側の送り手だけで、
/// 断れば何も変えず、`InSendMessage` (`active`) は降ろしていない送り手があるときだけ真。
#[kani::proof]
#[kani::unwind(5)]
fn user_replies_nest() {
    let mut replies = crate::win::user32::queue::Replies::<u8>::new();
    let mut model: [u8; 3] = [0; 3];
    let mut depth = 0usize;
    assert!(!replies.active());
    for _ in 0..3 {
        let sender: u8 = kani::any();
        if kani::any() {
            replies.begin(sender);
            model[depth] = sender;
            depth += 1;
        } else {
            let top = depth.checked_sub(1).map(|at| model[at]);
            let ended = replies.end(sender);
            assert!(ended == (top == Some(sender)));
            if ended {
                depth -= 1;
            }
        }
        assert!(replies.senders() == &model[..depth]);
        assert!(replies.active() == (depth > 0));
        assert!(replies.innermost() == depth.checked_sub(1).map(|at| model[at]));
    }
}

/// 新しい入力の印: 任意の印を二つ重ね、任意の取り出しで確かめる。選び方の無い PeekMessageA だけが確かめた時刻を
/// 覚え、どの取り出しも印を消し、待つ種類と重なる印だけを答える。
#[kani::proof]
#[kani::unwind(1)]
fn user_changes_follow_the_peeks() {
    use crate::win::user32::changes::{Changes, Seen};
    use crate::win::user32::retrieve::How;
    let mut changes = Changes::new();
    assert!(changes.seen() == Seen::Never && changes.pending(u32::MAX) == 0);
    let [first, second, mask]: [u32; 3] = kani::any();
    changes.mark(first);
    changes.mark(second);
    assert!(changes.pending(mask) == (first | second) & mask);
    assert!(changes.take(mask) == (first | second) & mask);
    assert!(changes.pending(u32::MAX) == (first | second) & !mask);
    let now = kome::Instant::from_nanos(kani::any());
    let mut asked = changes;
    assert!(asked.take(mask) == (first | second) & mask && asked.pending(u32::MAX) == (first | second) & !mask);
    let how = if kani::any() { How::Get } else { How::Peek { remove: kani::any() } };
    let target = match kani::any::<u8>() % 3 {
        0 => Target::Any,
        1 => Target::Thread,
        _ => Target::Window(Hwnd(kani::any())),
    };
    let range = if kani::any() { None } else { Some((kani::any(), kani::any())) };
    changes.checked(how, Filter { target, range }, now);
    assert!(changes.pending(u32::MAX) == 0);
    let full = matches!(how, How::Peek { .. }) && target == Target::Any && range.is_none();
    assert!(changes.seen() == if full { Seen::At(now) } else { Seen::Partly(now) });
}

/// タイマの期限が新しいか: 確かめていなければ新しく、確かめた時刻より後なら新しく、測っていない取り出しの前の期限は分からない。
#[kani::proof]
#[kani::unwind(1)]
fn user_timer_is_new_after_the_check() {
    use crate::win::user32::changes::{Seen, newer};
    let at = kome::Instant::from_nanos(kani::any());
    let due = kome::Instant::from_nanos(kani::any());
    assert!(newer(Seen::Never, due) == Some(true));
    assert!(newer(Seen::At(at), due) == Some(due > at));
    assert!(newer(Seen::Partly(at), due) == if due > at { Some(true) } else { None });
}

/// MsgWaitForMultipleObjects の測った待つ種類は QS_ALLINPUT・QS_KEY・QS_POSTMESSAGE・0xFF・0x4BF・QS_SENDMESSAGE・0x48 の七つだけ。任意の種類。
#[kani::proof]
#[kani::unwind(8)]
fn user_msgwait_masks() {
    let mask: u32 = kani::any();
    assert!(crate::win::user32::msgwait::measured_mask(mask) == matches!(mask, 0x04FF | 0x0001 | 0x0008 | 0x00FF | 0x04BF | 0x0040 | 0x0048));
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
