//! 完了ポートの知らせを送る関数と受ける関数の試験。偽の合図とメモリで、待ちの解け方を並べて差し込む。

use core::num::NonZeroU32;

use kome::{InstanceId, ObjectId, SignalMode, SignalSpec, ThreadId};
use proptest::prelude::*;
use sake_ordered::{BTreeMap, BTreeSet};
use sake_winapi::args::{Bool32, DataLength, Handle, Millis, Number};
use sake_winapi::guest::{Access, Cause, MemFault, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::wait::{Signals, Wait, Woken};

use super::{Announce, GetQueuedCompletionStatus, GetQueuedCompletionStatusEx, Receiving, Waiting, announce, post, post_queued_completion_status};
use crate::error::WinError;
use crate::ports::{Handed, Packet, PortKey, Ports};
use crate::status::Status;
use crate::testing;
use crate::ticks::Periods;
use crate::wait::calls::{Clock, Started};
use crate::word::{FALSE, TRUE};

const PORT: Handle = Handle(8);
const COUNT: Va = Va::new(0x1000);
const KEY: Va = Va::new(0x1004);
const OVERLAPPED: Va = Va::new(0x1008);
const ENTRIES: Va = Va::new(0x2000);
const REMOVED: Va = Va::new(0x3000);

/// ハンドル一つのポートと、書かれたメモリと、起こしたスレッドと立っている合図。
struct Fake {
    ports: Ports,
    port: PortKey,
    open: bool,
    me: ThreadId,
    memory: BTreeMap<u32, u8>,
    readonly: bool,
    woken: Vec<ThreadId>,
    levels: BTreeSet<ObjectId>,
    periods: Periods,
    signal: ObjectId,
}

fn thread(number: u32) -> ThreadId {
    ThreadId::saved(number, NonZeroU32::MIN, InstanceId::new(1))
}

impl Fake {
    fn new(limit: u32) -> Self {
        let (mut kernel, process) = testing::process();
        let ready = kernel.create_object(process, SignalSpec::new(SignalMode::Keep, 1)).unwrap();
        let signal = kernel.create_object(process, SignalSpec::new(SignalMode::Consume, 1)).unwrap();
        let mut ports = Ports::default();
        let port = ports.insert(limit, ready);
        Self { ports, port, open: true, me: thread(1), memory: BTreeMap::new(), readonly: false, woken: Vec::new(), levels: BTreeSet::new(), periods: Periods::default(), signal }
    }

    fn word(&self, at: Va) -> u32 {
        u32::from_le_bytes(core::array::from_fn(|byte| self.memory.get(&at.get().wrapping_add(u32::try_from(byte).unwrap())).copied().unwrap_or(0xAA)))
    }

    fn one(&mut self, millis: u32) -> Result<Step<Wait, Waiting>, Halt> {
        GetQueuedCompletionStatus::start(self, (PORT, COUNT, KEY, OVERLAPPED, Millis(millis)))
    }

    fn many(&mut self, room: u32, millis: u32, alertable: u32) -> Result<Step<Wait, Waiting>, Halt> {
        GetQueuedCompletionStatusEx::start(self, (PORT, ENTRIES, DataLength(room), REMOVED, Millis(millis), Bool32(alertable)))
    }

    fn send(&mut self, key: u32) -> Result<Answer, Halt> {
        post_queued_completion_status(self, (PORT, Number(key.wrapping_add(1)), Number(key), Va::new(key.wrapping_add(2))))
    }
}

impl Announce for Fake {
    fn ports(&mut self) -> &mut Ports {
        &mut self.ports
    }

    fn wake(&mut self, thread: ThreadId) -> Result<(), Halt> {
        self.woken.push(thread);
        Ok(())
    }

    fn level(&mut self, signal: ObjectId, set: bool) -> Result<(), Halt> {
        if set {
            self.levels.insert(signal);
        } else {
            self.levels.remove(&signal);
        }
        Ok(())
    }
}

impl Receiving for Fake {
    fn port_of(&self, handle: Handle) -> Option<PortKey> {
        (self.open && handle == PORT).then_some(self.port)
    }

    fn thread(&self) -> ThreadId {
        self.me
    }

    fn signal(&mut self) -> Result<ObjectId, Halt> {
        Ok(self.signal)
    }

    fn clock(&mut self) -> Clock<'_> {
        Clock { periods: &self.periods, now: Started(testing::process().0.now()) }
    }

    fn write(&mut self, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        if self.readonly {
            return Err(Halt::Fault(MemFault { addr: at.get(), access: Access::Write, cause: Cause::Protection }));
        }
        for (address, byte) in (at.get()..).zip(bytes) {
            self.memory.insert(address, *byte);
        }
        Ok(())
    }
}

fn done(value: Answer) -> Result<Step<Wait, Waiting>, Halt> {
    Ok(Step::Done(value))
}

fn waiting(step: Result<Step<Wait, Waiting>, Halt>) -> (Wait, Waiting) {
    match step {
        Ok(Step::Ask(wait, next)) => (wait, next),
        other => panic!("待たなかった: {other:?}"),
    }
}

#[test]
fn a_posted_packet_is_received() {
    let mut fake = Fake::new(1);
    assert_eq!(fake.send(7), Ok(Answer::new(TRUE)));
    assert!(fake.levels.contains(&fake.port.ready));
    assert_eq!(fake.one(0), done(Answer::new(TRUE)));
    assert_eq!([fake.word(COUNT), fake.word(KEY), fake.word(OVERLAPPED)], [8, 7, 9]);
    assert!(!fake.levels.contains(&fake.port.ready));
    for key in [1, 2, 3] {
        fake.send(key).unwrap();
    }
    assert_eq!(fake.many(2, 0, 0), done(Answer::new(TRUE)));
    assert_eq!([fake.word(REMOVED), fake.word(ENTRIES), fake.word(Va::new(ENTRIES.get() + 16))], [2, 1, 2]);
    assert_eq!(fake.ports.ports.get(&fake.port).unwrap().packets.len(), 1);
}

#[test]
fn a_posted_packet_wakes_the_waiter() {
    let mut fake = Fake::new(1);
    let (wait, next) = waiting(fake.one(50));
    assert_eq!(wait.signals, Signals::One(fake.signal));
    post(&mut fake, next.port, Packet { key: 3, overlapped: 4, status: Status::EndOfFile, count: 0 }).unwrap();
    assert_eq!(fake.woken, [fake.me]);
    assert_eq!(GetQueuedCompletionStatus::resume(&mut fake, next, Woken::Signaled(0)), done(Answer::fail(WinError::HANDLE_EOF, FALSE)));
    assert_eq!(fake.word(KEY), 3);
    fake.ports.remove(fake.port);
    assert_eq!(post(&mut fake, next.port, Packet { key: 3, overlapped: 4, status: Status::Success, count: 0 }), Ok(()));
}

#[test]
fn an_alerted_wait_leaves_the_line() {
    let mut fake = Fake::new(1);
    let (wait, next) = waiting(fake.many(1, 100, 1));
    assert!(wait.alertable);
    assert_eq!(GetQueuedCompletionStatusEx::resume(&mut fake, next, Woken::Alerted), done(Answer::fail(WinError::IO_COMPLETION, FALSE)));
    assert_eq!(fake.word(REMOVED), 0);
    assert!(fake.ports.ports.get(&fake.port).unwrap().waiters.is_empty());
    let (_, next) = waiting(fake.many(1, 0, 1));
    assert!(fake.ports.ports.get(&fake.port).unwrap().waiters.is_empty());
    assert_eq!(GetQueuedCompletionStatusEx::resume(&mut fake, next, Woken::TimedOut), done(Answer::fail(WinError::TIMED_OUT, FALSE)));
}

#[test]
fn what_cannot_be_received_is_cleared() {
    let mut fake = Fake::new(1);
    let (_, next) = waiting(fake.one(100));
    assert_eq!(GetQueuedCompletionStatus::resume(&mut fake, next, Woken::TimedOut), done(Answer::fail(WinError::TIMED_OUT, FALSE)));
    assert_eq!([fake.word(OVERLAPPED), fake.word(KEY)], [0, 0xAAAA_AAAA]);
    let (_, next) = waiting(fake.one(100));
    fake.ports.ports.get_mut(&next.port).unwrap().waiters.clear();
    fake.ports.handed.insert(fake.me, Handed::Abandoned);
    assert_eq!(GetQueuedCompletionStatus::resume(&mut fake, next, Woken::Signaled(0)), done(Answer::fail(WinError::ABANDONED_WAIT, FALSE)));
    assert_eq!(fake.word(KEY), 0);
    assert!(matches!(GetQueuedCompletionStatus::resume(&mut fake, next, Woken::Signaled(0)), Err(Halt::Broken(_))));
    assert!(matches!(GetQueuedCompletionStatus::resume(&mut fake, next, Woken::All), Err(Halt::Broken(_))));
    assert_eq!(GetQueuedCompletionStatus::resume(&mut fake, next, Woken::Refused), Err(Halt::Exhausted(kome::Resource::Objects)));
    fake.open = false;
    fake.memory.clear();
    assert_eq!(fake.one(100), done(Answer::fail(WinError::INVALID_HANDLE, FALSE)));
    assert_eq!(fake.word(OVERLAPPED), 0);
    assert_eq!(fake.many(1, 100, 0), done(Answer::fail(WinError::INVALID_HANDLE, FALSE)));
    assert_eq!(fake.word(REMOVED), 0xAAAA_AAAA);
    assert_eq!(fake.send(1), Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE)));
    assert_eq!(fake.many(0, 100, 0), done(Answer::fail(WinError::INVALID_PARAMETER, FALSE)));
}

#[test]
fn a_bad_pointer_faults() {
    let mut fake = Fake::new(1);
    fake.send(1).unwrap();
    fake.readonly = true;
    assert!(matches!(fake.one(0), Err(Halt::Fault(_))));
}

#[test]
fn a_worker_that_takes_a_procedure_stops_waiting() {
    let mut fake = Fake::new(1);
    let (_, next) = waiting(fake.one(100));
    fake.ports.alerted(fake.me);
    assert!(fake.ports.ports.get(&next.port).unwrap().waiters.is_empty());
    fake.ports.alerted(thread(9));
    fake.ports.alerted(fake.me);
    fake.send(1).unwrap();
    assert!(fake.woken.is_empty());
}

/// 一手。
#[derive(Clone, Copy, Debug)]
enum Move {
    Send(u32),
    Receive(u32, u32),
    Resume(u32, u8),
    Announce,
}

fn moves() -> impl Strategy<Value = Vec<Move>> {
    let one = prop_oneof![
        (0..1000u32).prop_map(Move::Send),
        (1..4u32, prop_oneof![Just(0), Just(100)]).prop_map(|(thread, millis)| Move::Receive(thread, millis)),
        (1..4u32, 0..3u8).prop_map(|(thread, how)| Move::Resume(thread, how)),
        Just(Move::Announce),
    ];
    prop::collection::vec(one, 0..40)
}

proptest! {
    /// どの順に送り、受け、時間切れや手続きで解けても、送った知らせは一度だけ受けられるか列に残る。
    #[test]
    fn no_packet_is_lost_or_repeated(limit in 1..3u32, moves in moves()) {
        let mut fake = Fake::new(limit);
        let mut blocked = BTreeMap::new();
        let (mut sent, mut received) = (Vec::new(), Vec::new());
        for step in moves {
            match step {
                Move::Send(key) => {
                    fake.send(key).unwrap();
                    sent.push(key);
                }
                Move::Receive(number, millis) => {
                    if !blocked.contains_key(&number) {
                        fake.me = thread(number);
                        match fake.one(millis).unwrap() {
                            Step::Ask(_, next) => {
                                blocked.insert(number, next);
                            }
                            Step::Done(answer) if answer.value == TRUE => received.push(fake.word(KEY)),
                            Step::Done(_) => {}
                        }
                    }
                }
                Move::Resume(number, how) => {
                    let Some(next) = blocked.get(&number).copied() else { continue };
                    fake.me = thread(number);
                    let handed = fake.woken.contains(&fake.me);
                    let woken = match (handed, how) {
                        (true, _) => Woken::Signaled(0),
                        (false, 0) => Woken::TimedOut,
                        (false, 1) => Woken::Alerted,
                        (false, _) => continue,
                    };
                    fake.woken.retain(|thread| *thread != fake.me);
                    let step = GetQueuedCompletionStatus::resume(&mut fake, next, woken).unwrap();
                    if step == Step::Done(Answer::new(TRUE)) {
                        received.push(fake.word(KEY));
                    }
                    blocked.remove(&number);
                }
                Move::Announce => {
                    let port = fake.port;
                    announce(&mut fake, &[], port).unwrap();
                    let left = !fake.ports.ports.get(&port).unwrap().packets.is_empty();
                    prop_assert_eq!(fake.levels.contains(&port.ready), left);
                }
            }
        }
        received.extend(fake.ports.handed.values().filter_map(|handed| match handed {
            Handed::Packet(packet) => Some(packet.key),
            Handed::Abandoned => None,
        }));
        received.extend(fake.ports.ports.get(&fake.port).unwrap().packets.iter().map(|packet| packet.key));
        sent.sort_unstable();
        received.sort_unstable();
        prop_assert_eq!(sent, received);
    }
}
