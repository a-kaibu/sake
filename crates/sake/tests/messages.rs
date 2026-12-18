//! メッセージの列の規則 (sake::win::user32::User::take) の性質試験。
//!
//! 無作為な投函・PostQuitMessage・タイマの設定と削除・時刻の進みの列の上で、取り出すたびに
//! 次を確かめる。投函したメッセージは単純な模型 (FIFO の列と終了コード) と比べる。
//!
//! - 選び方に合う投函したメッセージがあれば、その最も古いものが出る (WM_QUIT やタイマより先)。
//! - 無ければ、PostQuitMessage の後なら WM_QUIT が出る (選び方の範囲に関わらない)。
//! - 無ければ、期限を過ぎた選び方に合うタイマの WM_TIMER が出る。取り出したら、そのタイマの
//!   期限は今より後へ進む (何周期過ぎても一つだけ)。
//! - 何も出ないとき、選び方に合うタイマの次の期限は今より後 (待ちが空回りしない)。

#[cfg(test)]
mod messages {
    use std::collections::VecDeque;

    use kome::{AddrWidth, Instant, InstanceId, Kernel, Limits, PageSize, SignalMode, SignalSpec, Start, ThreadId};
    use proptest::prelude::*;
    use sake::win::user32::{Filter, Hwnd, Message, Point, Queue, Target, User, WM_QUIT, WM_TIMER};

    const WINDOWS: [u32; 2] = [0x0001_0002, 0x0001_0004];

    #[derive(Clone, Debug)]
    enum Op {
        Post { hwnd: u32, message: u32 },
        Quit(u32),
        SetTimer { hwnd: u32, id: u32, millis: u32 },
        Kill { hwnd: u32, id: u32 },
        Advance(u64),
        Take { target: u8, first: u32, last: u32, remove: bool },
    }

    fn hwnd() -> impl Strategy<Value = u32> {
        prop_oneof![Just(0u32), Just(WINDOWS[0]), Just(WINDOWS[1])]
    }

    fn op() -> impl Strategy<Value = Op> {
        let message = prop_oneof![0x400u32..0x408, Just(0x10u32)];
        prop_oneof![
            (hwnd(), message).prop_map(|(hwnd, message)| Op::Post { hwnd, message }),
            (0u32..4).prop_map(Op::Quit),
            (hwnd(), 1u32..4, 0u32..40).prop_map(|(hwnd, id, millis)| Op::SetTimer { hwnd, id, millis }),
            (hwnd(), 1u32..4).prop_map(|(hwnd, id)| Op::Kill { hwnd, id }),
            (0u64..60_000_000).prop_map(Op::Advance),
            (0u8..4, prop_oneof![Just(0u32), 0x400u32..0x408, Just(WM_TIMER)], 0u32..8, any::<bool>())
                .prop_map(|(target, first, span, remove)| Op::Take { target, first, last: first.saturating_add(span), remove }),
        ]
    }

    fn kernel() -> (Kernel, ThreadId, kome::ObjectId) {
        let mut kernel = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0;
        let (process, _) = kernel.create_process(AddrWidth::Bits32, PageSize::new(4096).unwrap()).unwrap();
        let (thread, _) = kernel.create_thread(process, Start::Ready).unwrap();
        let wake = kernel.create_object(process, SignalSpec::new(SignalMode::Consume, 1)).unwrap();
        (kernel, thread, wake)
    }

    fn filter(target: u8, first: u32, last: u32) -> Filter {
        let target = match target {
            0 => Target::Any,
            1 => Target::Thread,
            2 => Target::Window(Hwnd(WINDOWS[0])),
            _ => Target::Window(Hwnd(WINDOWS[1])),
        };
        Filter::new(target, first, last)
    }

    /// 実機でスレッド宛てに 1 件ずつ投函し PeekMessageA (PM_NOREMOVE) で測定。
    /// 行が下限、列が上限。下位ビットから順に messages の各番号を選ぶかを表す。
    #[test]
    fn exhaustive_message_ranges() {
        let bounds = [0, 0x100, 0x101, 0x102, 0x400, 0xffff];
        let messages = [0, 0x100, 0x101, 0x102, 0x400, 0x8000, 0xfffe, 0xffff];
        let measured: [[u8; 6]; 6] = [
            [0xff, 0x03, 0x07, 0x0f, 0x1f, 0xff],
            [0xfe, 0x02, 0x06, 0x0e, 0x1e, 0xfe],
            [0xfc, 0xf9, 0x04, 0x0c, 0x1c, 0xfc],
            [0xf8, 0xf1, 0xf3, 0x08, 0x18, 0xf8],
            [0xf0, 0xe1, 0xe3, 0xe7, 0x10, 0xf0],
            [0x80, 0x01, 0x03, 0x07, 0x0f, 0x80],
        ];
        for (first, row) in bounds.into_iter().zip(measured) {
            for (last, mut mask) in bounds.into_iter().zip(row) {
                let filter = Filter::new(Target::Thread, first, last);
                for number in messages {
                    assert_eq!(filter.accepts(0, number), mask & 1 != 0, "{first:#x}..={last:#x} message={number:#x}");
                    mask >>= 1;
                }
            }
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

        #[test]
        fn taking_follows_the_windows_order(ops in prop::collection::vec(op(), 1..60)) {
            let (_kernel, thread, wake) = kernel();
            let mut user = User::default();
            user.queues.insert(thread, Queue::new(wake));
            let mut posted: VecDeque<(u32, u32)> = VecDeque::new();
            let mut quit: Option<u32> = None;
            let mut now = Instant::ZERO;
            for op in ops {
                match op {
                    Op::Post { hwnd, message } => {
                        user.queues.get_mut(&thread).unwrap().posted.push_back(Message { hwnd, message, wparam: 0, lparam: 0, time: 0, pt: Point::default() });
                        posted.push_back((hwnd, message));
                    }
                    Op::Quit(code) => {
                        user.queues.get_mut(&thread).unwrap().quit = Some(code);
                        quit = Some(code);
                    }
                    Op::SetTimer { hwnd, id, millis } => {
                        user.set_timer(thread, hwnd, id, millis, 0, now).unwrap();
                    }
                    Op::Kill { hwnd, id } => {
                        user.kill_timer(thread, hwnd, id);
                    }
                    Op::Advance(nanos) => now = Instant::from_nanos(now.nanos().saturating_add(nanos)),
                    Op::Take { target, first, last, remove } => {
                        let filter = filter(target, first, last);
                        let got = user.take(thread, filter, remove, now);
                        let oldest = posted.iter().position(|(hwnd, message)| filter.accepts(*hwnd, *message));
                        if let Some(at) = oldest {
                            let (hwnd, message) = posted[at];
                            let got = got.unwrap();
                            prop_assert_eq!((got.hwnd, got.message), (hwnd, message));
                            if remove {
                                posted.remove(at);
                            }
                        } else if let Some(code) = quit {
                            let got = got.unwrap();
                            prop_assert_eq!((got.hwnd, got.message, got.wparam), (0, WM_QUIT, code));
                            if remove {
                                quit = None;
                            }
                        } else if let Some(got) = got {
                            prop_assert_eq!(got.message, WM_TIMER);
                            prop_assert!(filter.accepts(got.hwnd, WM_TIMER));
                            let timer = user.timers.iter().find(|timer| timer.hwnd == got.hwnd && timer.id == got.wparam).unwrap();
                            if remove {
                                prop_assert!(timer.due > now, "取り出したタイマの期限が進まない");
                            } else {
                                prop_assert!(timer.due <= now);
                            }
                        } else {
                            let due = user.timers.iter().any(|timer| timer.due <= now && filter.accepts(timer.hwnd, WM_TIMER));
                            prop_assert!(!due, "期限を過ぎたタイマが出ない");
                            if let Some(next) = user.next_due(thread, filter) {
                                prop_assert!(next > now, "待ちの期限が今より前");
                            }
                        }
                    }
                }
            }
        }
    }
}
