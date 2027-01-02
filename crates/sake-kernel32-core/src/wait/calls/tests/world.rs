//! 待つ関数を動かす世界: 本物の kome の合図と mutex の表に、ハンドルの表だけを並びで代える。

use core::num::NonZeroU32;

use kome::{Deadline, Instant, InstanceId, Kernel, ObjectId, ProcessId, SignalMode, SignalOp, SignalSpec, ThreadId, WaitMode};
use sake_ordered::BTreeMap;
use sake_winapi::args::AccessMask;
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Operation, Step};
use sake_winapi::wait::{Wait, Woken};

use super::rule::Thing;
use crate::handles::rights::{Kind, Rights};
use crate::handles::{FileKey, Handles, MutexRef, Object, SectionRights, Signal};
use crate::sync::{EndKey, MutexKey, Mutexes, SectionKey};
use crate::testing;
use crate::ticks::Periods;
use crate::wait::calls::many::Gatherer;
use crate::wait::calls::single::Signaler;
use crate::wait::calls::{Clock, Started, Waiter};
use crate::wait::handles::{Ends, Lookup, Outside};
use crate::wait::mutex::Mutex;

/// 並びのものが持つ kome の合図と mutex。
#[derive(Clone, Copy)]
pub enum Opened {
    Mutex(MutexKey, ObjectId),
    Event(ObjectId),
    Semaphore(ObjectId),
    Section,
    Missing,
}

/// スレッドと非同期のファイルは無い。
struct Threads;

impl Outside for Threads {
    fn exit_of(&self, _: u32) -> Option<ObjectId> {
        None
    }

    fn number_of(&self, thread: ThreadId) -> Option<u32> {
        (1..5).find(|number| self::thread(*number) == thread)
    }

    fn signal_of(&self, _: FileKey) -> Option<ObjectId> {
        None
    }
}

/// 並びの順にハンドルを開いた表 (位置 n のもののハンドルは 4n)。開いていないものは何も開かない。
fn table(opened: &[Opened]) -> Handles {
    let mut handles = Handles::default();
    let all = |kind| Rights::created(kind, AccessMask(0x001F_0003));
    for &opened in opened {
        let object = match opened {
            Opened::Mutex(key, _) => Object::Mutex(MutexRef { key, rights: all(Kind::Mutex) }),
            Opened::Event(signal) => Object::Event(Signal { object: signal, rights: all(Kind::Event) }),
            Opened::Semaphore(signal) => Object::Semaphore(Signal { object: signal, rights: all(Kind::Semaphore) }),
            Opened::Section => Object::Section(SectionKey::new(0), SectionRights::All),
            Opened::Missing => continue,
        };
        handles.insert(object).unwrap();
    }
    handles
}

/// 名前のパイプは無い。
struct NoEnds;

impl Ends for NoEnds {
    fn lamp_of(&self, _: EndKey, _: ProcessId) -> Option<ObjectId> {
        None
    }
}

pub fn thread(number: u32) -> ThreadId {
    ThreadId::saved(number, NonZeroU32::MIN, InstanceId::new(1))
}

/// 世界。
pub struct World {
    pub kernel: Kernel,
    pub process: ProcessId,
    /// ハンドルの表と、開いた順の中身。
    pub handles: Handles,
    pub opened: Vec<Opened>,
    pub mutexes: Mutexes,
    pub periods: Periods,
    pub now: Instant,
    pub memory: BTreeMap<u32, u8>,
    /// 呼ぶスレッドの番号。
    pub me: u32,
}

impl World {
    /// `things` の並ぶ世界。
    pub fn new(things: &[Thing]) -> Self {
        let (mut kernel, process) = testing::process();
        let mut mutexes = Mutexes::default();
        let mut signal = |thing: &Thing, max| kernel.create_object(process, SignalSpec::new(SignalMode::Consume, max).starting_at(thing.signals().unwrap())).unwrap();
        let opened: Vec<Opened> = things
            .iter()
            .map(|thing| match thing {
                Thing::Mutex { owner, .. } => {
                    let signal = signal(thing, 1);
                    Opened::Mutex(mutexes.add(Mutex::new(signal, *owner)).unwrap(), signal)
                }
                Thing::Event { .. } => Opened::Event(signal(thing, 1)),
                Thing::Semaphore { .. } => Opened::Semaphore(signal(thing, 2)),
                Thing::Section => Opened::Section,
                Thing::Missing => Opened::Missing,
            })
            .collect();
        Self { kernel, process, handles: table(&opened), opened, mutexes, periods: Periods::default(), now: Instant::from_nanos(5_000_000_000), memory: BTreeMap::new(), me: 1 }
    }

    /// 呼ぶスレッドの借りる状態と、残りの kome とメモリ。
    fn parts(&mut self) -> (Waiter<'_>, &mut Kernel, Guest<'_>) {
        let lookup = Lookup { handles: &self.handles, outside: &Threads, ends: &NoEnds, process: self.process };
        (Waiter { lookup, mutexes: &mut self.mutexes, clock: Clock { periods: &self.periods, now: Started(self.now) }, thread: thread(self.me) }, &mut self.kernel, Guest::new(&mut self.memory, self.process))
    }

    pub fn waiter(&mut self) -> Waiter<'_> {
        self.parts().0
    }

    pub fn gatherer(&mut self) -> Gatherer<'_> {
        let (waiter, _, guest) = self.parts();
        Gatherer { waiter, guest }
    }

    pub fn signaler(&mut self) -> Signaler<'_> {
        let process = self.process;
        let (waiter, kernel, _) = self.parts();
        Signaler { waiter, kernel, process }
    }

    /// kome のする待ちの決まりどおりに解く。積まれた手続き `queued` は、警告可能な待ちだけが先に受ける。
    fn settle(&mut self, wait: &Wait, queued: bool) -> Woken {
        if wait.alertable && queued {
            return Woken::Alerted;
        }
        let signals = wait.signals.as_slice();
        let counts: Vec<u64> = signals.iter().map(|signal| self.kernel.signal_count(self.process, *signal).unwrap()).collect();
        let ready = |count: &u64| *count > 0;
        let (woken, taken): (Woken, &[ObjectId]) = match wait.mode {
            WaitMode::Any => match counts.iter().position(ready) {
                Some(place) => (Woken::Signaled(u32::try_from(place).unwrap()), core::slice::from_ref(&signals[place])),
                None => (Woken::TimedOut, &[]),
            },
            WaitMode::All if !signals.is_empty() && counts.iter().all(ready) => (Woken::All, signals),
            WaitMode::All => (Woken::TimedOut, &[]),
        };
        for signal in taken {
            let left = self.kernel.signal_count(self.process, *signal).unwrap().saturating_sub(1);
            self.kernel.signal(self.process, *signal, SignalOp::Set(left)).unwrap();
        }
        woken
    }

    /// 関数が答えるまで進め、答えと、待った期限を返す。`view` が関数の借りる状態を切り出す。
    pub fn run<O: Operation<Ask = Wait>>(&mut self, args: O::Args, queued: bool, view: impl for<'a> Fn(&'a mut Self) -> O::State<'a>) -> Ran {
        let mut step = O::start(view(self), args).unwrap();
        let mut waited = None;
        loop {
            match step {
                Step::Done(answer) => return (answer, waited),
                Step::Ask(wait, next) => {
                    assert!(waited.is_none(), "一度しか待たない");
                    let woken = self.settle(&wait, queued);
                    waited = Some((wait.deadline, woken));
                    step = O::resume(view(self), next, woken).unwrap();
                }
            }
        }
    }

    /// スレッド `me` が終わる。
    pub fn exit(&mut self, me: u32) {
        for signal in self.mutexes.abandon(me, true) {
            self.kernel.signal(self.process, signal, SignalOp::Add(1)).unwrap();
        }
    }

    /// ハンドルごとの、合図の数と mutex の持ち主。
    pub fn seen(&self) -> Vec<(Option<u64>, Option<u32>)> {
        self.opened
            .iter()
            .map(|opened| match opened {
                Opened::Mutex(key, signal) => (self.kernel.signal_count(self.process, *signal).ok(), (1..5).find(|me| self.mutexes.get(*key).unwrap().held_by(*me))),
                Opened::Event(signal) | Opened::Semaphore(signal) => (self.kernel.signal_count(self.process, *signal).ok(), None),
                Opened::Section | Opened::Missing => (None, None),
            })
            .collect()
    }
}

/// 答えと、待った期限と解け方。
pub type Ran = (Answer, Option<(Deadline, Woken)>);

/// 答えの値と最後のエラー。
pub fn said(answer: Answer) -> (u32, Option<WinError>) {
    (answer.value, answer.error)
}
