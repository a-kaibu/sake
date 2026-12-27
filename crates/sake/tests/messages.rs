//! メッセージの列の規則 (sake_user32::User::take) の性質試験。
//!
//! 無作為な投函・PostQuitMessage・タイマの設定と削除・時刻の進みの列の上で、取り出すたびに
//! 単純な模型 (FIFO の列、終了コード、作った順のタイマの列) と比べる。模型の規則は Windows 実機で
//! 測ったもの (guest/quitqueue.golden・guest/timerorder.golden):
//!
//! - 選び方に合う投函したメッセージがあれば、その最も古いものが出る (WM_QUIT やタイマより先)。
//! - 無ければ、PostQuitMessage の後で、列に投函が一つも残っていなければ WM_QUIT が出る (選び方の範囲に
//!   関わらない。選び方に合わない投函が残れば出ない)。
//! - 無ければ、期限を過ぎた選び方に合うタイマのうち、期限の後の時計の割り込みが最も早く、同じなら最も後に
//!   作ったもの (置き直しても作った順は変わらない。周期・期限・TIMERPROC は置き換わる) の WM_TIMER が出る (lParam は TIMERPROC)。取り出したら、そのタイマの期限は今より後の最も近い周期の倍数へ進む (何周期過ぎても一つだけ)。
//! - 何も出ないとき、選び方に合うタイマの次の期限は今より後 (待ちが空回りしない)。

#[cfg(test)]
#[path = "common/kernel.rs"]
mod kernel;

#[cfg(test)]
mod messages {
    use super::kernel::a_thread_and;
    use std::collections::VecDeque;

    use kome::{AddrWidth, Instant, InstanceId, Kernel, Limits, PageSize, SignalMode, SignalSpec, Start, ThreadId};
    use proptest::prelude::*;
    use sake::win::ticks::interrupt_at_or_after;
    use sake::win::args::Hwnd;
    use sake_user32::{Filter, Key, Message, MessageRange, Point, Queue, Queues, Setting, Target, TickCount, User, TIMER_MAXIMUM, TIMER_MINIMUM, WM_QUIT, WM_TIMER};

    const WINDOWS: [u32; 2] = [0x0001_0002, 0x0001_0004];

    #[derive(Clone, Debug)]
    enum Op {
        Post { hwnd: u32, message: u32 },
        Quit(u32),
        SetTimer { hwnd: u32, id: u64, millis: u32, proc_addr: u32 },
        Kill { hwnd: u32, id: u64 },
        Advance(u64),
        Take { target: u8, first: u32, last: u32, remove: bool },
    }

    fn hwnd() -> impl Strategy<Value = u32> {
        prop_oneof![Just(0u32), Just(WINDOWS[0]), Just(WINDOWS[1])]
    }

    /// タイマの番号。x64 のプログラムは 32 ビットより大きい番号も使う。
    fn timer_id() -> impl Strategy<Value = u64> {
        prop_oneof![1u64..4, (1u64..4).prop_map(|id| id | (1 << 32))]
    }

    fn op() -> impl Strategy<Value = Op> {
        let message = prop_oneof![0x400u32..0x408, Just(0x10u32)];
        prop_oneof![
            (hwnd(), message).prop_map(|(hwnd, message)| Op::Post { hwnd, message }),
            (0u32..4).prop_map(Op::Quit),
            (hwnd(), timer_id(), 0u32..40, prop_oneof![Just(0u32), Just(0x0040_1000), Just(0x0040_2000)]).prop_map(|(hwnd, id, millis, proc_addr)| Op::SetTimer { hwnd, id, millis, proc_addr }),
            (hwnd(), timer_id()).prop_map(|(hwnd, id)| Op::Kill { hwnd, id }),
            (0u64..60_000_000).prop_map(Op::Advance),
            (0u8..4, prop_oneof![Just(0u32), 0x400u32..0x408, Just(WM_TIMER)], 0u32..8, any::<bool>())
                .prop_map(|(target, first, span, remove)| Op::Take { target, first, last: first.saturating_add(span), remove }),
        ]
    }

    fn filter(target: u8, first: u32, last: u32) -> Filter {
        let target = match target {
            0 => Target::Any,
            1 => Target::Thread,
            2 => Target::Window(Hwnd(WINDOWS[0])),
            _ => Target::Window(Hwnd(WINDOWS[1])),
        };
        Filter::new(target, MessageRange { first, last })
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
                let filter = Filter::new(Target::Thread, MessageRange { first, last });
                for number in messages {
                    assert_eq!(filter.accepts(Hwnd(0), number), mask & 1 != 0, "{first:#x}..={last:#x} message={number:#x}");
                    mask >>= 1;
                }
            }
        }
    }

    /// 模型のタイマ (作った順に並べる)。
    #[derive(Clone, Copy, Debug)]
    struct ModelTimer {
        hwnd: u32,
        id: u64,
        period: u64,
        due: u64,
        proc_addr: u32,
    }

    /// 列の表の操作 (どのスレッドか、入れる起こす合図の番号)。
    #[derive(Clone, Copy, Debug)]
    enum TableOp {
        Insert(usize, usize),
        Remove(usize),
        Get(usize),
    }

    fn table_op() -> impl Strategy<Value = TableOp> {
        prop_oneof![
            (0usize..5, 0usize..5).prop_map(|(thread, wake)| TableOp::Insert(thread, wake)),
            (0usize..5).prop_map(TableOp::Remove),
            (0usize..5).prop_map(TableOp::Get),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

        /// スレッドごとの列の表は、スレッドの番号で引く整列した写像 (BTreeMap) と同じ答えと並びになる。
        #[test]
        fn queues_follow_a_sorted_map(ops in prop::collection::vec(table_op(), 1..40)) {
            let mut kernel = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0;
            let (process, _) = kernel.create_process(AddrWidth::Bits32, PageSize::new(4096).unwrap()).unwrap();
            let mut threads = Vec::new();
            let mut wakes = Vec::new();
            for _ in 0..5 {
                threads.push(kernel.create_thread(process, Start::Ready).unwrap().0);
                wakes.push(kernel.create_object(process, SignalSpec::new(SignalMode::Consume, 1)).unwrap());
            }
            // 作った順と番号の順が違っても並びを確かめられるよう、逆の順に使う。
            threads.reverse();
            let mut queues = Queues::new();
            let mut model: sake_ordered::BTreeMap<ThreadId, kome::ObjectId> = sake_ordered::BTreeMap::new();
            for op in ops {
                match op {
                    TableOp::Insert(thread, wake) => {
                        let old = queues.insert(threads[thread], Queue::new(wakes[wake], kome::Instant::ZERO)).map(|queue| queue.wake);
                        prop_assert_eq!(old, model.insert(threads[thread], wakes[wake]));
                    }
                    TableOp::Remove(thread) => {
                        let old = queues.remove(&threads[thread]).map(|queue| queue.wake);
                        prop_assert_eq!(old, model.remove(&threads[thread]));
                    }
                    TableOp::Get(thread) => {
                        prop_assert_eq!(queues.get(&threads[thread]).map(|queue| queue.wake), model.get(&threads[thread]).copied());
                        prop_assert_eq!(queues.contains(&threads[thread]), model.contains_key(&threads[thread]));
                        let got = queues.get_mut(&threads[thread]).map(|queue| queue.wake);
                        prop_assert_eq!(got, model.get(&threads[thread]).copied());
                    }
                }
                let listed: Vec<(ThreadId, kome::ObjectId)> = queues.slots().iter().map(|(thread, queue)| (*thread, queue.wake)).collect();
                let expected: Vec<(ThreadId, kome::ObjectId)> = model.iter().map(|(thread, wake)| (*thread, *wake)).collect();
                prop_assert_eq!(listed, expected);
            }
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

        #[test]
        fn taking_follows_the_windows_order(ops in prop::collection::vec(op(), 1..60)) {
            let (_kernel, thread, [wake]) = a_thread_and();
            let mut user = User::new(sake::run::Screen::Xga);
            user.queues.insert(thread, Queue::new(wake, kome::Instant::ZERO));
            let mut posted: VecDeque<(u32, u32)> = VecDeque::new();
            let mut quit: Option<u32> = None;
            let mut timers: Vec<ModelTimer> = Vec::new();
            let mut now = Instant::ZERO;
            for op in ops {
                match op {
                    Op::Post { hwnd, message } => {
                        user.queues.get_mut(&thread).unwrap().post(Message { hwnd, message, wparam: 0, lparam: 0, time: TickCount::from_guest(0), pt: Point::default() });
                        posted.push_back((hwnd, message));
                    }
                    Op::Quit(code) => {
                        user.queues.get_mut(&thread).unwrap().post_quit(code);
                        quit = Some(code);
                    }
                    Op::SetTimer { hwnd, id, millis, proc_addr } => {
                        let id = user.timers.set(Key { thread, hwnd, id }, Setting { millis, proc_addr }, now).unwrap();
                        let period = u64::from(millis.clamp(TIMER_MINIMUM, TIMER_MAXIMUM)).saturating_mul(1_000_000);
                        let due = now.nanos().saturating_add(period);
                        match timers.iter_mut().find(|timer| timer.hwnd == hwnd && timer.id == id) {
                            Some(timer) => {
                                timer.period = period;
                                timer.due = due;
                                timer.proc_addr = proc_addr;
                            }
                            None => timers.push(ModelTimer { hwnd, id, period, due, proc_addr }),
                        }
                    }
                    Op::Kill { hwnd, id } => {
                        let had = timers.iter().any(|timer| timer.hwnd == hwnd && timer.id == id);
                        prop_assert_eq!(user.timers.kill(Key { thread, hwnd, id }), had);
                        timers.retain(|timer| !(timer.hwnd == hwnd && timer.id == id));
                    }
                    Op::Advance(nanos) => now = Instant::from_nanos(now.nanos().saturating_add(nanos)),
                    Op::Take { target, first, last, remove } => {
                        let filter = filter(target, first, last);
                        let got = user.take(thread, filter, remove, now);
                        let oldest = posted.iter().position(|(hwnd, message)| filter.accepts(Hwnd(*hwnd), *message));
                        if let Some(at) = oldest {
                            let (hwnd, message) = posted[at];
                            let got = got.unwrap();
                            prop_assert_eq!((got.hwnd, got.message), (hwnd, message));
                            if remove {
                                posted.remove(at);
                            }
                        } else if let (Some(code), true) = (quit, posted.is_empty()) {
                            let got = got.unwrap();
                            prop_assert_eq!((got.hwnd, got.message, got.wparam), (0, WM_QUIT, u64::from(code)));
                            if remove {
                                quit = None;
                            }
                        } else if let Some(timer) = timers
                            .iter_mut()
                            .rev()
                            .filter(|timer| timer.due <= now.nanos() && filter.accepts(Hwnd(timer.hwnd), WM_TIMER))
                            .min_by_key(|timer| interrupt_at_or_after(Instant::from_nanos(timer.due)))
                        {
                            let got = got.unwrap();
                            prop_assert_eq!((got.hwnd, got.message, got.wparam, got.lparam), (timer.hwnd, WM_TIMER, timer.id, u64::from(timer.proc_addr)));
                            if remove {
                                let late = now.nanos().saturating_sub(timer.due);
                                let periods = late.checked_div(timer.period).unwrap().saturating_add(1);
                                timer.due = timer.due.saturating_add(periods.saturating_mul(timer.period));
                            }
                            let real = user.timers.iter().find(|real| real.hwnd == timer.hwnd && real.id == timer.id).unwrap();
                            prop_assert_eq!(real.due.nanos(), timer.due);
                            if remove {
                                prop_assert!(timer.due > now.nanos(), "取り出したタイマの期限が進まない");
                            }
                        } else {
                            prop_assert_eq!(got, None);
                            if let Some(next) = user.next_due(thread, filter) {
                                prop_assert!(next > now, "待ちの期限が今より前");
                                let want = timers.iter().filter(|timer| filter.accepts(Hwnd(timer.hwnd), WM_TIMER)).map(|timer| timer.due).min();
                                prop_assert_eq!(Some(next.nanos()), want);
                            }
                        }
                    }
                }
            }
        }
    }
}
