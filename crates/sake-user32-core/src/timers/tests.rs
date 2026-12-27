//! タイマの置き方と出る順の、どの手の列でも成り立つ性質の試験。

use core::cell::Cell;
use core::num::NonZeroU64;

use kome::{AddrWidth, InstanceId, Instant, Kernel, Limits, PageSize, Start, ThreadId};
use proptest::prelude::{ProptestConfig, Strategy, prop, prop_assert, prop_assert_eq, prop_oneof, proptest};

use super::{FIRST_THREAD_TIMER, Key, Setting, TIMER_MAXIMUM, TIMER_MINIMUM, Taking, Timer, TimerTable, earliest, expired, following};

#[derive(Clone, Debug)]
enum Op {
    Set { thread: usize, hwnd: u32, id: u64, millis: u32 },
    Kill { thread: usize, hwnd: u32, id: u64 },
    ForgetWindow(u32),
    ForgetThread(usize),
    Advance(u64),
    Take { thread: usize, hwnd: Option<u32>, remove: bool },
}

fn op() -> impl Strategy<Value = Op> {
    let id = prop_oneof![0u64..3, u64::from(FIRST_THREAD_TIMER - 3)..=u64::from(FIRST_THREAD_TIMER), u64::MAX - 2..=u64::MAX];
    prop_oneof![
        (0usize..2, 0u32..3, id.clone(), 0u32..60).prop_map(|(thread, hwnd, id, millis)| Op::Set { thread, hwnd, id, millis }),
        (0usize..2, 0u32..3, id).prop_map(|(thread, hwnd, id)| Op::Kill { thread, hwnd, id }),
        (0u32..3).prop_map(Op::ForgetWindow),
        (0usize..2).prop_map(Op::ForgetThread),
        (0u64..80_000_000).prop_map(Op::Advance),
        (0usize..2, prop::option::of(0u32..3), proptest::bool::ANY).prop_map(|(thread, hwnd, remove)| Op::Take { thread, hwnd, remove }),
    ]
}

/// 割り込みの番号の代わりの格子。
fn grid(at: Instant) -> u64 {
    at.nanos().div_ceil(15_625_000)
}

/// 一つの kome の二つのスレッド。
fn threads() -> [ThreadId; 2] {
    let mut kernel = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0;
    let (process, _) = kernel.create_process(AddrWidth::Bits32, PageSize::new(4096).unwrap()).unwrap();
    std::array::from_fn(|_| kernel.create_thread(process, Start::Ready).unwrap().0)
}

struct Model {
    key: Key,
    period: u64,
    due: u64,
    order: u64,
    proc_addr: u32,
}

#[test]
fn running_out_of_thread_timer_numbers() {
    let [thread, _] = threads();
    let mut table = TimerTable { next_thread: 1, ..TimerTable::default() };
    let key = Key { thread, hwnd: 0, id: 0 };
    assert_eq!(table.set(key, Setting { millis: 1, proc_addr: 0 }, Instant::ZERO), None);
    assert!(table.is_empty());
    assert_eq!(table.next_order, 1);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 置き換え・新しい番号・外すこと・出る順・取り出した後の期限が、手本の列と一致する。
    #[test]
    fn timers_agree_with_a_model(ops in prop::collection::vec(op(), 1..60)) {
        let threads = threads();
        let mut table = TimerTable::default();
        let mut model: Vec<Model> = Vec::new();
        let mut now = 0u64;
        let mut orders = 0u64;
        let mut fresh = FIRST_THREAD_TIMER;
        for (step, op) in ops.into_iter().enumerate() {
            match op {
                Op::Set { thread, hwnd, id, millis } => {
                    let key = Key { thread: threads[thread], hwnd, id };
                    let proc_addr = u32::try_from(step).unwrap();
                    let got = table.set(key, Setting { millis, proc_addr }, Instant::from_nanos(now));
                    let period = u64::from(millis.clamp(TIMER_MINIMUM, TIMER_MAXIMUM)).saturating_mul(1_000_000);
                    let due = now.saturating_add(period);
                    if let Some(timer) = model.iter_mut().find(|timer| timer.key == key && (hwnd != 0 || id != 0)) {
                        (timer.period, timer.due, timer.proc_addr) = (period, due, proc_addr);
                        prop_assert_eq!(got, Some(id));
                    } else {
                        let id = if hwnd == 0 {
                            let issued = u64::from(fresh);
                            fresh = fresh.saturating_sub(1);
                            issued
                        } else {
                            id
                        };
                        prop_assert_eq!(got, Some(id));
                        model.push(Model { key: Key { id, ..key }, period, due, order: orders, proc_addr });
                        orders = orders.saturating_add(1);
                    }
                }
                Op::Kill { thread, hwnd, id } => {
                    let key = Key { thread: threads[thread], hwnd, id };
                    let had = model.iter().any(|timer| timer.key == key);
                    prop_assert_eq!(table.kill(key), had);
                    model.retain(|timer| timer.key != key);
                }
                Op::ForgetWindow(hwnd) => {
                    table.forget_window(hwnd);
                    model.retain(|timer| timer.key.hwnd != hwnd);
                }
                Op::ForgetThread(thread) => {
                    table.forget_thread(threads[thread]);
                    model.retain(|timer| timer.key.thread != threads[thread]);
                }
                Op::Advance(nanos) => now = now.saturating_add(nanos),
                Op::Take { thread, hwnd, remove } => {
                    let thread = threads[thread];
                    let accepts = |window: u32| hwnd.is_none_or(|wanted| wanted == window);
                    let soonest = model.iter().filter(|timer| timer.key.thread == thread && accepts(timer.key.hwnd)).map(|timer| timer.due).min();
                    prop_assert_eq!(earliest(&table, thread, accepts).map(Instant::nanos), soonest);
                    let want = model
                        .iter_mut()
                        .filter(|timer| timer.key.thread == thread && timer.due <= now && accepts(timer.key.hwnd))
                        .min_by_key(|timer| (grid(Instant::from_nanos(timer.due)), u64::MAX.saturating_sub(timer.order)));
                    let asked = Cell::new(0u32);
                    let interrupt = |at| {
                        asked.set(asked.get().saturating_add(1));
                        grid(at)
                    };
                    let got = table.take(&Taking { thread, remove, now: Instant::from_nanos(now), accepts, interrupt });
                    match want {
                        Some(want) => {
                            let got = got.unwrap();
                            prop_assert_eq!(Key { thread: got.thread, hwnd: got.hwnd, id: got.id }, want.key);
                            prop_assert_eq!((got.proc_addr, got.due.nanos()), (want.proc_addr, want.due));
                            if remove {
                                while want.due <= now {
                                    want.due = want.due.saturating_add(want.period);
                                }
                            }
                        }
                        None => prop_assert!(got.is_none()),
                    }
                }
            }
            prop_assert_eq!(table.len(), model.len());
            for (timer, want) in table.iter().zip(&model) {
                prop_assert_eq!((timer.due.nanos(), timer.order), (want.due, want.order));
            }
        }
    }

    /// 進めた期限は今より後の一周期以内で、周期の倍数だけ後。見ただけのタイマの印は、見た後の次の周期で立つ。
    #[test]
    fn restarting_and_looking_move_to_the_next_period(period in 1u64..1_000_000, due in 0u64..1_000_000, late in 0u64..10_000_000) {
        let [thread, _] = threads();
        let now = Instant::from_nanos(due.saturating_add(late));
        let start = Timer { thread, hwnd: 0, id: 1, period: NonZeroU64::new(period).unwrap(), due: Instant::from_nanos(due), proc_addr: 0, order: 0, looked: None };
        let next = following(start.due, start.period, now);
        prop_assert!(next > now && next.nanos().saturating_sub(now.nanos()) <= period);
        prop_assert_eq!(next.nanos().saturating_sub(due).checked_rem(period), Some(0));
        let mut restarted = start;
        restarted.restart(now);
        prop_assert_eq!((restarted.due, restarted.fires()), (next, next));
        let looked = Timer { looked: Some(now), ..start };
        prop_assert_eq!(looked.fires(), next);
        prop_assert_eq!(start.fires(), start.due);
    }
}

proptest! {
    #[test]
    fn an_expired_timer_is_the_one_asked_for(millis in 0u32..100, later in 0u64..200_000_000) {
        let thread = threads()[0];
        let mut table = TimerTable::default();
        table.set(Key { thread, hwnd: 1, id: 2 }, Setting { millis, proc_addr: 0 }, Instant::from_nanos(0));
        let fires = table.first().map(Timer::fires).unwrap();
        let now = Instant::from_nanos(later);
        prop_assert_eq!(expired(&table, Key { thread, hwnd: 1, id: 2 }, now), (fires <= now).then_some(fires));
        prop_assert_eq!(expired(&table, Key { thread, hwnd: 1, id: 3 }, now), None);
    }
}
