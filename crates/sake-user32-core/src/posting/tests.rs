//! 投函の性質。

use kome::{Instant, InstanceId, ObjectId, ThreadId};
use proptest::prelude::*;
use sake_geom::Point;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::handles::ThreadIds;
use sake_winapi::args::{Hwnd, MessageNumber, ThreadNumber, Ansi};
use sake_winapi::error::WinError;
use sake_winapi::portable::{MessageLparam, MessageWparam};
use sake_winapi::step::{Answer, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use super::{PostMessage, PostThreadMessage, Postal, Sending};
use crate::queue::{Queue, Queues};
use crate::queued::QueueAsk;
use crate::testing::{no_strays, thread_of, visible_window};
use crate::windows::Windows;

const WINDOW: Hwnd = Hwnd(2);
/// WM_USER。どの値でもそのまま積む番号。
const USER: u32 = 0x400;

struct One;

impl ThreadIds for One {
    fn thread_with_id(&self, id: u32) -> Option<ThreadId> {
        (id == 7).then(|| thread_of(2))
    }
}

fn postal<'a>(queues: &'a mut Queues<()>, windows: &'a Windows) -> Postal<'a, ()> {
    Postal { queues, windows, strays: no_strays(), ids: &One, thread: thread_of(1), code_page: CodePage::Japanese, now: Instant::from_nanos(0), cursor: Point { x: 0, y: 0 } }
}

proptest! {
    /// ウィンドウ宛ての投函は、持ち主の列に積んでから起こして TRUE になる。
    #[test]
    fn a_posted_message_reaches_the_owners_queue(message in USER..0x2_0000, wparam: u64, lparam: u64) {
        let windows = visible_window(WINDOW, Point { x: 10, y: 10 });
        let mut queues = Queues::default();
        let args = (WINDOW, MessageNumber(message), MessageWparam(wparam), MessageLparam(lparam));
        let asked = PostMessage::<Ansi, ()>::start(postal(&mut queues, &windows), args);
        let Ok(Step::Ask(QueueAsk::Open(owner), next)) = asked else { return Err(TestCaseError::fail("列を開く頼みでない")) };
        prop_assert!(owner == thread_of(1));
        let wake = ObjectId::saved(1, core::num::NonZeroU32::MIN, InstanceId::new(1));
        queues.insert(owner, Queue::new(wake, Instant::from_nanos(0)));
        let woken = PostMessage::<Ansi, ()>::resume(postal(&mut queues, &windows), next, ());
        let told = matches!(woken, Ok(Step::Ask(QueueAsk::Wake(thread, signal), Sending::Woken)) if thread == owner && signal == wake);
        prop_assert!(told);
        let done = PostMessage::<Ansi, ()>::resume(postal(&mut queues, &windows), Sending::Woken, ());
        prop_assert!(matches!(done, Ok(Step::Done(answer)) if answer == Answer::new(TRUE)));
        prop_assert!(queues.get(&owner).is_some_and(|queue| queue.changes().pending(crate::changes::QS_POSTMESSAGE) != 0));
    }

    /// 列を持たないスレッドと無いスレッドへは投函できず、列を作らない。
    #[test]
    fn a_thread_without_a_queue_is_not_posted_to(id in 0_u32..12, message in USER..0x2_0000) {
        let windows = visible_window(WINDOW, Point { x: 10, y: 10 });
        let mut queues = Queues::default();
        let args = (ThreadNumber(id), MessageNumber(message), MessageWparam(0), MessageLparam(0));
        let done = PostThreadMessage::<Ansi, ()>::start(postal(&mut queues, &windows), args);
        prop_assert!(matches!(done, Ok(Step::Done(answer)) if answer == Answer::fail(WinError::INVALID_THREAD_ID, FALSE)));
        prop_assert!(!queues.contains(&thread_of(2)));
    }
}
