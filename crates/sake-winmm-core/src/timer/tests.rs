use kome::{AddrWidth, InstanceId, Kernel, Limits, PageSize, SignalMode, SignalSpec, Start};
use proptest::prelude::*;
use sake_kernel32_core::handles::Signal;
use sake_kernel32_core::handles::rights::{Kind, Rights};
use sake_winapi::args::AccessMask;
use sake_winapi::guest::{Memory, Va};

use super::*;

/// 本物の kome だけを持つ世界。時計はゲストのメモリに触れない。
struct Outside(Kernel);

impl Memory for Outside {
    fn load(&mut self, _: ProcessId, _: Va, _: &mut [u8]) -> Result<(), Halt> {
        Err(Halt::Broken(sake_core::end::Broken::State("時計がメモリを読んだ")))
    }

    fn store(&mut self, _: ProcessId, _: Va, _: &[u8]) -> Result<(), Halt> {
        Err(Halt::Broken(sake_core::end::Broken::State("時計がメモリを書いた")))
    }

    fn writable(&mut self, _: ProcessId, _: Va, _: usize) -> Result<(), Halt> {
        Err(Halt::Broken(sake_core::end::Broken::State("時計がメモリを調べた")))
    }
}

impl Signals for Outside {
    fn kernel(&mut self) -> &mut Kernel {
        &mut self.0
    }
}

/// 時計のスレッドのある時計と、その世界。
struct Bench {
    timers: Timers,
    handles: Handles,
    outside: Outside,
    process: ProcessId,
    caller: ThreadId,
    event: (Handle, ObjectId),
    idle: ObjectId,
}

fn bench() -> Bench {
    let (mut kernel, _) = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap();
    let (process, _) = kernel.create_process(AddrWidth::Bits32, PageSize::new(4096).unwrap()).unwrap();
    let thread = kernel.create_thread(process, Start::Ready).unwrap().0;
    let caller = kernel.create_thread(process, Start::Ready).unwrap().0;
    let wake = kernel.create_object(process, SignalSpec::new(SignalMode::Consume, 1)).unwrap();
    let idle = kernel.create_object(process, SignalSpec::new(SignalMode::Keep, 1).starting_at(1)).unwrap();
    let object = kernel.create_object(process, SignalSpec::new(SignalMode::Keep, 1)).unwrap();
    let mut handles = Handles::default();
    let signal = Signal { object, rights: Rights::created(Kind::Event, AccessMask(0x001F_0003)) };
    let handle = handles.insert(Object::Event(signal)).unwrap();
    let mut timers = Timers::default();
    timers.started(Service { thread, wake, idle });
    Bench { timers, handles, outside: Outside(kernel), process, caller, event: (handle, object), idle }
}

impl Bench {
    fn turn(&mut self, millis: u64) -> Turn {
        let world = World { handles: &self.handles, signals: &mut self.outside, process: self.process };
        self.timers.turn(world, at(millis)).unwrap()
    }

    fn count(&self, object: ObjectId) -> u64 {
        self.outside.0.signal_count(self.process, object).unwrap()
    }
}

fn at(millis: u64) -> Instant {
    Instant::from_nanos(millis.saturating_mul(1_000_000))
}

fn event(due: u64, period: Option<u64>, notify: Notify, synchronous: bool) -> Event {
    Event { due: at(due), period: period.map(|millis| Duration::from_nanos(millis.saturating_mul(1_000_000))), notify, user: 7, synchronous }
}

proptest::proptest! {
    #[test]
    fn a_due_time_follows_now(now: u64, span: u64) {
        let got = due_after(Instant::from_nanos(now), Duration::from_nanos(span)).map(Instant::nanos);
        proptest::prop_assert_eq!(got, now.checked_add(span));
    }

    #[test]
    fn a_timer_number_follows_the_last_one(last: u32) {
        proptest::prop_assert_eq!(next_number(last).map(u64::from), (last < u32::MAX).then(|| u64::from(last) + 1));
    }

    #[test]
    fn a_delay_in_range_is_that_many_milliseconds(delay: u32) {
        let in_range = (PERIOD_MIN..=PERIOD_MAX).contains(&delay);
        let got = span(delay).map(Duration::nanos);
        proptest::prop_assert_eq!(got, in_range.then(|| u64::from(delay) * 1_000_000));
    }

    #[test]
    fn a_periodic_timer_advances_by_its_period(due: u64, period: Option<u64>) {
        let event = Event { due: Instant::from_nanos(due), period: period.map(Duration::from_nanos), notify: Notify::Call(1), user: 2, synchronous: false };
        let got = event.fired().map(|fired| match fired {
            Fired::Again(next) => Some(next.due.nanos()),
            Fired::Once => None,
        });
        let want = match period {
            Some(period) => due.checked_add(period).map(Some),
            None => Some(None),
        };
        proptest::prop_assert_eq!(got, want);
    }

    /// 消すと、残っているか呼んでいてまだ消していない番号だけが成功する。
    #[test]
    fn killing_follows_the_model(steps in prop::collection::vec((0..3u8, 0..6u32, any::<bool>(), any::<bool>()), 0..30)) {
        let mut bench = bench();
        let service = bench.timers.service().unwrap();
        let mut model = BTreeMap::new();
        let mut running: Option<(u32, bool, bool)> = None;
        let mut now = 0u64;
        for (step, id, flag, other) in steps {
            match step {
                0 => {
                    let made = bench.timers.add(event(now.saturating_add(u64::from(id)), flag.then_some(5), Notify::Call(1), other)).unwrap();
                    model.insert(made, (now.saturating_add(u64::from(id)), flag, other));
                }
                1 => {
                    let thread = if other { bench.caller } else { service.thread };
                    let live = running.is_some_and(|(run, _, killed)| run == id && !killed);
                    let present = model.remove(&id).is_some();
                    let want = match running {
                        Some((run, synchronous, false)) if run == id => {
                            running = Some((run, synchronous, true));
                            if synchronous && other { Killed::After(service.idle) } else { Killed::Now }
                        }
                        _ => if present || id == 0 { Killed::Now } else { Killed::Missing },
                    };
                    prop_assert_eq!(bench.timers.kill(id, thread), want, "live {}", live);
                }
                _ => {
                    now = now.saturating_add(3);
                    running = None;
                    let due = model.iter().filter(|(_, timer)| timer.0 <= now).map(|(id, timer)| (timer.0, *id)).min();
                    let turn = bench.turn(now);
                    match due {
                        Some((time, id)) => {
                            let (_, periodic, synchronous) = *model.get(&id).unwrap();
                            if periodic {
                                model.insert(id, (time.saturating_add(5), periodic, synchronous));
                            } else {
                                model.remove(&id);
                            }
                            running = Some((id, synchronous, false));
                            prop_assert_eq!(turn, Turn::Call { callback: 1, id, user: 7 });
                        }
                        None => prop_assert!(matches!(turn, Turn::Sleep(_))),
                    }
                    prop_assert_eq!(bench.count(bench.idle), u64::from(due.is_none()));
                }
            }
        }
    }

    /// 期限の来たイベントの時計は、立てるか一瞬立てて、次の期限まで眠る。
    #[test]
    fn a_turn_rings_the_timers_that_are_due(due in 0..10u64, now in 0..20u64, pulsed: bool, periodic: bool) {
        let mut bench = bench();
        let (handle, object) = bench.event;
        let notify = if pulsed { Notify::Pulse(handle) } else { Notify::Set(handle) };
        let id = bench.timers.add(event(due, periodic.then_some(4), notify, false)).unwrap();
        let turn = bench.turn(now);
        let rung = due <= now;
        prop_assert_eq!(bench.count(object), u64::from(rung && !pulsed));
        let next = if !rung { Some(due) } else if periodic { Some(due.saturating_add(now.saturating_sub(due).div_euclid(4).saturating_add(1).saturating_mul(4))) } else { None };
        prop_assert_eq!(turn, Turn::Sleep(next.map_or(Deadline::Never, |next| Deadline::At(at(next)))));
        let want = if next.is_some() { Killed::Now } else { Killed::Missing };
        prop_assert_eq!(bench.timers.kill(id, bench.caller), want);
    }

    /// 時計のスレッドは一つだけ。
    #[test]
    fn only_the_service_thread_serves(other: bool) {
        let bench = bench();
        let thread = bench.timers.service().unwrap().thread;
        let asked = if other { thread } else { bench.caller };
        prop_assert_eq!(bench.timers.serves(asked), other);
    }
}
