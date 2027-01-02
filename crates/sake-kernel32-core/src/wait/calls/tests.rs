//! 待つ関数の呼び出しの列の性質。合図は本物の kome、待ちを解くのは kome の決まりを書いた試験の側。

mod rule;
mod world;

use kome::Deadline;
use proptest::prelude::*;
use sake_winapi::args::{Bool32, Handle, Millis, Number};
use sake_winapi::error::{INFINITE, WAIT_IO_COMPLETION};
use sake_winapi::guest::Va;
use sake_winapi::portable::HandlesIn;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::wait::Woken;

use super::many::{WaitForMultipleObjects, WaitForMultipleObjectsEx};
use super::pool::{refusal, wait_refusal};
use super::single::{SignalObjectAndWait, Sleep, SleepEx, WaitForSingleObject, WaitForSingleObjectEx, release_mutex};
use super::{Clock, Started, deadline_after};
use crate::cases::Kernel32Case;
use crate::wait::handles::{Unwaitable, Waitable};
use rule::{Caller, Thing};
use world::{Ran, World, said};

/// 自分のプロセスの疑似ハンドル。
const OURSELVES: u32 = 0xFFFF_FFFF;

/// ハンドルの並びの番地。
const LIST: u32 = 0x5000;

/// 並びの位置 `place` のもののハンドルの値。
const fn value(place: u32) -> Handle {
    Handle(if place == OURSELVES { place } else { place.saturating_mul(4) })
}

/// 一つの出来事。
#[derive(Clone, Debug)]
enum Act {
    Single { handle: u32 },
    Release { handle: u32 },
    SignalAndWait { signal: u32, handle: u32 },
    Several { handles: Vec<u32>, all: bool },
    Exit,
}

/// どのスレッドが、どう呼ぶか。
#[derive(Clone, Copy, Debug)]
struct How {
    me: u32,
    millis: u32,
    alertable: bool,
    queued: bool,
}

fn handle() -> impl Strategy<Value = u32> {
    prop_oneof![20 => 1..6u32, 1 => Just(6u32), 1 => Just(7u32), 1 => Just(OURSELVES)]
}

fn act() -> impl Strategy<Value = Act> {
    let listed = prop_oneof![40 => 1..6u32, 1 => 6..8u32];
    prop_oneof![
        6 => handle().prop_map(|handle| Act::Single { handle }),
        4 => (1..8u32).prop_map(|handle| Act::Release { handle }),
        6 => (handle(), handle()).prop_map(|(signal, handle)| Act::SignalAndWait { signal, handle }),
        6 => (prop::collection::vec(listed, 0..5), any::<bool>()).prop_map(|(handles, all)| Act::Several { handles, all }),
        1 => (64..66usize, 1..6u32).prop_map(|(count, handle)| Act::Several { handles: vec![handle; count], all: false }),
        1 => Just(Act::Exit),
    ]
}

fn how() -> impl Strategy<Value = How> {
    (1..4u32, prop::sample::select(vec![0, 7, INFINITE]), any::<bool>(), prop::bool::weighted(0.3)).prop_map(|(me, millis, alertable, queued)| How { me, millis, alertable, queued })
}

/// 疑似ハンドルでなければその番号。
fn opened(handle: u32) -> Option<u32> {
    (handle != OURSELVES).then_some(handle)
}

fn waited(handle: u32, How { millis, alertable, queued, .. }: How, world: &mut World) -> Ran {
    let (handle, millis) = (value(handle), Millis(millis));
    if alertable { world.run::<WaitForSingleObjectEx>((handle, millis, Bool32(1)), queued, World::waiter) } else { world.run::<WaitForSingleObject>((handle, millis), queued, World::waiter) }
}

fn signaled((signal, handle): (u32, u32), How { millis, alertable, queued, .. }: How, world: &mut World) -> Ran {
    world.run::<SignalObjectAndWait>((value(signal), value(handle), Millis(millis), Bool32(u32::from(alertable))), queued, World::signaler)
}

fn gathered(handles: &[u32], all: bool, How { millis, alertable, queued, .. }: How, world: &mut World) -> Ran {
    world.memory = handles.iter().flat_map(|handle| value(*handle).0.to_le_bytes()).zip(LIST..).map(|(byte, at)| (at, byte)).collect();
    let (count, list, all, millis) = (Number(u32::try_from(handles.len()).unwrap()), HandlesIn::narrow(Va::new(LIST)), Bool32(u32::from(all)), Millis(millis));
    if alertable {
        world.run::<WaitForMultipleObjectsEx>((count, list, all, millis, Bool32(1)), queued, World::gatherer)
    } else {
        world.run::<WaitForMultipleObjects>((count, list, all, millis), queued, World::gatherer)
    }
}

/// 始めの並び。
fn things() -> [Thing; 6] {
    let free = Thing::Mutex { owner: None, depth: 0, abandoned: false };
    [free, Thing::Mutex { owner: Some(1), depth: 1, abandoned: false }, Thing::Event { set: true }, Thing::Event { set: false }, Thing::Semaphore { count: 1 }, Thing::Section]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// どの列でも、関数は、合図の数と持ち主を一つずつ進める規則と同じに答え、同じ状態を残す。
    #[test]
    fn every_sequence_of_waits_follows_the_rule(acts in prop::collection::vec((act(), how()), 0..40)) {
        let mut things = things();
        let mut world = World::new(&things);
        for (act, how) in acts {
            world.me = how.me;
            let caller = Caller { me: how.me, alerted: how.alertable && how.queued };
            let ((answer, waited), want) = match act {
                Act::Release { handle } => {
                    let answer = release_mutex(world.signaler(), (value(handle),)).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
                    ((answer, None), rule::release(&mut things, handle, how.me))
                }
                Act::Single { handle } => (waited(handle, how, &mut world), rule::single(&mut things, opened(handle), caller)),
                Act::SignalAndWait { signal, handle } => (signaled((signal, handle), how, &mut world), rule::signal_and_wait(&mut things, opened(signal), opened(handle), caller)),
                Act::Several { handles, all } => (gathered(&handles, all, how, &mut world), rule::several(&mut things, &handles, all, caller)),
                Act::Exit => {
                    world.exit(how.me);
                    rule::exit(&mut things, how.me);
                    continue;
                }
            };
            prop_assert_eq!(said(answer), want);
            match waited {
                // 取れなかった待ちは、頼まれた期限まで待つ。
                Some((deadline, Woken::TimedOut)) if answer.value == 258 => prop_assert_eq!(deadline, deadline_after(&world.periods, Started(world.now), how.millis)),
                // 持っている mutex だけで済む待ちは、時を進めない。
                Some((deadline, Woken::TimedOut)) => prop_assert_eq!(deadline, Deadline::At(world.now)),
                Some((_, Woken::Signaled(_) | Woken::All | Woken::Alerted | Woken::Refused)) | None => {}
            }
            let want: Vec<_> = things.iter().map(|thing| (thing.signals(), if let Thing::Mutex { owner, .. } = thing { *owner } else { None })).collect();
            prop_assert_eq!(world.seen(), want);
        }
    }

    /// 時間だけの待ちは、頼まれた期限を待ち、手続きを呼んだときだけ WAIT_IO_COMPLETION を返す。
    #[test]
    fn a_sleep_waits_for_its_deadline(millis in prop_oneof![Just(0u32), Just(INFINITE), any::<u32>()], alertable in any::<bool>()) {
        let world = World::new(&[]);
        let clock = || Clock { periods: &world.periods, now: Started(world.now) };
        let started = [SleepEx::start(clock(), (Millis(millis), Bool32(u32::from(alertable)))), Sleep::start(clock(), (Millis(millis),))];
        for (step, alertable) in started.into_iter().zip([alertable, false]) {
            let Ok(Step::Ask(wait, ())) = step else { return Err(TestCaseError::fail("待たない")) };
            prop_assert_eq!(wait.deadline, deadline_after(&world.periods, Started(world.now), millis));
            prop_assert_eq!((wait.signals.as_slice().len(), wait.alertable), (0, alertable));
        }
        for (woken, value) in [(Woken::Alerted, WAIT_IO_COMPLETION), (Woken::TimedOut, 0), (Woken::Refused, 0)] {
            prop_assert_eq!(Sleep::resume(clock(), (), woken), Ok(Step::Done(Answer::new(value))));
        }
    }

    /// 読めないハンドルの並びは、待たずに止める。
    #[test]
    fn unreadable_handles_stop_the_wait(count in 1..65u32, missing in any::<prop::sample::Index>()) {
        let mut world = World::new(&things());
        world.memory = (LIST..LIST.saturating_add(count.saturating_mul(4))).map(|at| (at, 0)).collect();
        let hole = *missing.get(&world.memory.keys().copied().collect::<Vec<_>>());
        world.memory.remove(&hole);
        let step = WaitForMultipleObjects::start(world.gatherer(), (Number(count), HandlesIn::narrow(Va::new(LIST)), Bool32(0), Millis(0)));
        prop_assert_eq!(step, Err(Halt::Refused(Kernel32Case::UnreadableWaitHandles.into())));
    }
}

/// もの `thing` を、スレッドの置き場の待ちに置けない状態 (0 なら置ける)。
const fn pool_status(thing: Thing) -> u32 {
    match thing {
        Thing::Event { .. } | Thing::Semaphore { .. } => 0,
        Thing::Mutex { .. } => 0xC000_00F1,
        Thing::Section => 0xC000_0022,
        Thing::Missing => 0xC000_0008,
    }
}

/// 開いているハンドルの指すもの。
fn thing() -> impl Strategy<Value = Thing> {
    prop_oneof![
        Just(Thing::Mutex { owner: None, depth: 0, abandoned: false }),
        any::<bool>().prop_map(|set| Thing::Event { set }),
        (0..3u32).prop_map(|count| Thing::Semaphore { count }),
        Just(Thing::Section),
    ]
}

proptest! {
    /// スレッドの置き場の待ちは、ハンドルの種類ごとに別の状態で断り、合図の有無では変わらない。
    #[test]
    fn a_pool_wait_tells_every_handle_apart(things in prop::collection::vec(thing(), 1..6)) {
        let mut world = World::new(&things);
        for (place, thing) in (1..).zip(things.into_iter().chain([Thing::Missing])) {
            prop_assert_eq!(wait_refusal(world.waiter().lookup, (value(place),)), Ok(Answer::new(pool_status(thing))));
        }
        prop_assert_eq!(wait_refusal(world.waiter().lookup, (value(OURSELVES),)), Err(Halt::Refused(Kernel32Case::PseudoHandle.into())));
    }
}

/// 権利の無いハンドルは写像と同じ状態で断り、扱わない使い方はそのまま知らせる。
#[test]
fn a_pool_wait_names_what_it_refuses() {
    assert_eq!(refusal(Waitable::Failed(Unwaitable::Forbidden)), Ok(0xC000_0022));
    assert_eq!(refusal(Waitable::Ourselves), Err(Kernel32Case::WaitProcess));
    assert_eq!(refusal(Waitable::Refused(Kernel32Case::WaitToken)), Err(Kernel32Case::WaitToken));
}
