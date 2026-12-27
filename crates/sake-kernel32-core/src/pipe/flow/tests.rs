//! 呼び出しを進めて知らせる所の試験: 偽の外の世界で、どの順の呼び出し・終了・閉じることでも知らせが失われず二度にならないこと。

use core::num::NonZeroU32;

use kome::{InstanceId, ObjectId, ProcessId, SignalMode, SignalSpec, ThreadId};
use proptest::prelude::*;
use sake_ordered::{BTreeMap, BTreeSet};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use super::*;
use crate::pipe::link::{Built, Link, Mode, Work};
use crate::pipe::rights::Rights;
use crate::pipe::table::Waiter;
use crate::pipe::table::types::{After, Asker, Lamp, Later, Notice, Quiet};
use crate::ports::{Binding, PortKey};
use crate::testing;

const BOTH: Rights = Rights::READ_END.with(Rights::WRITE_END);

/// 偽の外の世界。合図と書き込みと知らせを覚える。
pub(crate) struct Fake {
    pub(crate) pipes: Pipes<u8>,
    pub(crate) me: ProcessId,
    pub(crate) other: ProcessId,
    object: ObjectId,
    event: ObjectId,
    dead: BTreeSet<ProcessId>,
    pub(crate) signals: Vec<(ProcessId, ObjectId, u64)>,
    released: Vec<ObjectId>,
    writes: BTreeMap<u32, Vec<u8>>,
    pub(crate) posted: Vec<(ProcessId, PortKey, Packet)>,
    unwritable: Option<u32>,
}

impl Reach for Fake {
    fn alive(&mut self, process: ProcessId) -> bool {
        !self.dead.contains(&process)
    }

    fn signal(&mut self, process: ProcessId, object: ObjectId, value: u64) -> Result<(), Halt> {
        assert!(self.alive(process), "終わったプロセスに合図しない");
        self.signals.push((process, object, value));
        Ok(())
    }

    fn release(&mut self, process: ProcessId, object: ObjectId) -> Result<(), Halt> {
        assert!(self.alive(process), "終わったプロセスの保持は減らさない");
        self.released.push(object);
        Ok(())
    }

    fn write(&mut self, _: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        if self.unwritable == Some(at.get()) {
            return Err(Halt::Broken(Broken::State("書けない番地")));
        }
        self.writes.insert(at.get(), bytes.to_vec());
        Ok(())
    }
}

impl World for Fake {
    type Name = u8;

    fn pipes(&mut self) -> &mut Pipes<u8> {
        &mut self.pipes
    }

    fn post(&mut self, process: ProcessId, port: PortKey, packet: Packet) -> Result<(), Halt> {
        self.posted.push((process, port, packet));
        Ok(())
    }
}

fn thread(number: u32) -> ThreadId {
    ThreadId::saved(number, NonZeroU32::MIN, InstanceId::new(1))
}

impl Fake {
    pub(crate) fn new() -> Self {
        let (mut kernel, me) = testing::process();
        let other = testing::another(&mut kernel);
        let object = kernel.create_object(me, SignalSpec::new(SignalMode::Keep, 1)).unwrap();
        let event = kernel.create_object(me, SignalSpec::new(SignalMode::Keep, 1)).unwrap();
        Self { pipes: Pipes::default(), me, other, object, event, dead: BTreeSet::new(), signals: Vec::new(), released: Vec::new(), writes: BTreeMap::new(), posted: Vec::new(), unwritable: None }
    }

    fn lamp(&self, overlapped: bool) -> Lamp {
        Lamp { object: self.object, process: self.me, overlapped }
    }

    /// つながった名前の無いパイプのサーバーとクライアント。
    pub(crate) fn joined(&mut self) -> (LinkKey, EndKey, EndKey) {
        let mut family = self.pipes.nameless();
        family.outward = true;
        let link = Link::new(Built { message: false, rooms: [4, 4], mode: Mode::default(), serial: false });
        let server = self.pipes.serve(link, family, Some(1), [4, 4], (BOTH, Some(self.lamp(true))));
        let key = self.pipes.joined(server).unwrap().0;
        let client = self.pipes.join(key, BOTH, Some(self.lamp(true))).unwrap();
        (key, server, client)
    }

    fn later(&self, end: EndKey, link: LinkKey, base: u32) -> Later {
        let notice = Notice { base: Va::new(base), event: Some(self.event), silent: false };
        Later { end, link, notice, buffer: Va::new(base.wrapping_add(0x100)), lamp: self.lamp(true), width: Word::Narrow, port: None, quiet: Quiet::default() }
    }

    /// `end` に `work` を頼む。`later` が無ければ待つ呼び出し。
    fn ask(&mut self, end: EndKey, (number, process): (u32, ProcessId), later: Option<Later>, work: Work) {
        let after = later.is_none().then(|| After::of(self.lamp(false), &work));
        let asker = Asker { thread: thread(number), process, signal: Some(self.object), after, later };
        let _ = self.pipes.ask(end, asker, work);
    }

    fn settle(&mut self, key: LinkKey) -> Result<(), Halt> {
        let me = self.me;
        advance(self, key, (me, None))
    }
}

#[test]
fn a_finished_request_is_told_where_it_asked() {
    let mut world = Fake::new();
    let (key, server, client) = world.joined();
    let me = world.me;
    let port = Binding { port: PortKey::new(7, world.event), key: 3 };
    let later = Later { port: Some(port), ..world.later(server, key, 0x1000) };
    world.ask(server, (1, me), Some(later), Work::Read(4));
    world.settle(key).unwrap();
    assert!(world.writes.is_empty());
    world.ask(client, (2, me), None, Work::Write(b"ab".to_vec()));
    world.settle(key).unwrap();
    assert_eq!(world.writes.get(&0x1100).unwrap().as_slice(), b"ab");
    assert_eq!(world.writes.get(&0x1000).unwrap().as_slice(), [0, 0, 0, 0, 2, 0, 0, 0]);
    assert!(world.signals.contains(&(me, world.event, 1)));
    assert_eq!(world.released, [world.event]);
    assert_eq!(world.posted[0].2, Packet { key: 3, overlapped: 0x1000, status: Status::Success, count: 2 });
    assert_eq!(world.pipes.done.remove(&thread(2)), Some(Done::Wrote(2)));

    // 他のプロセスの要求は、届ける箱に積む。イベントが無ければ端の合図を立てる。
    let notice = Notice { base: Va::new(0x2000), event: None, silent: false };
    let other = world.other;
    let later = Later { notice, port: Some(port), ..world.later(server, key, 0x2000) };
    world.ask(server, (3, other), Some(later), Work::Read(4));
    assert_eq!(cancel(&mut world, server, (me, other), Which::All).unwrap(), 1);
    assert_eq!(world.writes.get(&0x2000).unwrap()[..4], Status::Cancelled.code().to_le_bytes());
    assert_eq!(world.pipes.take_outbox().len(), 1);
    assert_eq!(world.signals.last(), Some(&(me, world.object, 1)));

    // 消した知らせは立てない。書けない番地は失われた要求。終わったプロセスには何もしない。
    let quiet = Later { notice, quiet: Quiet { port: false, handle: true }, ..world.later(server, key, 0x2000) };
    let told = world.signals.len();
    deliver(&mut world, me, &quiet, Done::Fine).unwrap();
    assert_eq!(world.signals.len(), told);
    world.unwritable = Some(0x2000);
    assert!(deliver(&mut world, me, &quiet, Done::Fine).is_err());
    assert!(deliver(&mut world, me, &quiet, Done::Looked(Mode::default())).is_err());
    world.unwritable = None;
    report(&mut world, (me, me), &quiet, (0, Status::Success)).unwrap();
    assert_eq!(world.posted.len(), 1);
    let lamp = world.lamp(false);
    apply(&mut world, After::of(lamp, &Work::Flush), &Done::Refused(Status::Cancelled)).unwrap();
    assert_eq!(world.signals.last(), Some(&(me, world.object, 0)));
    world.dead.insert(me);
    let told = world.signals.len();
    light(&mut world, lamp, 1).unwrap();
    assert_eq!(world.signals.len(), told);
}

#[test]
fn waiters_for_a_name_wake_together() {
    let mut world = Fake::new();
    let (key, server, client) = world.joined();
    let (me, object) = (world.me, world.object);
    for number in [1, 2] {
        world.pipes.waiters.asleep.insert(thread(number), Waiter { process: me, signal: object, name: 1 });
    }
    world.pipes.waiters.asleep.insert(thread(3), Waiter { process: me, signal: object, name: 2 });
    stir(&mut world, &1).unwrap();
    assert!(world.pipes.waiters.told.is_empty(), "空きが無ければ起こさない");
    close(&mut world, me, client).unwrap();
    close(&mut world, me, server).unwrap();
    assert_eq!(world.pipes.waiters.told.len(), 2);
    assert!(world.pipes.waiters.told.values().all(Result::is_err), "名前が無くなった");
    assert_eq!(world.pipes.waiters.asleep.len(), 1);
    assert!(!world.pipes.links.contains_key(&key));
    assert_eq!(world.released, [object, object]);
}

#[test]
fn the_input_reaches_its_reader() {
    let mut world = Fake::new();
    let me = world.me;
    assert!(!feed_input(&mut world, me, b"x").unwrap());
    close_input(&mut world, me).unwrap();
    let end = world.pipes.open_input();
    world.ask(end, (1, me), None, Work::Read(8));
    assert!(feed_input(&mut world, me, b"ab").unwrap());
    assert_eq!(world.pipes.done.remove(&thread(1)), Some(Done::Read(b"ab".to_vec(), false)));
    world.ask(end, (1, me), None, Work::Read(8));
    close_input(&mut world, me).unwrap();
    assert!(matches!(world.pipes.done.remove(&thread(1)), Some(Done::Refused(_))));
    close_input(&mut world, me).unwrap();
}

/// 一手。
#[derive(Clone, Copy, Debug)]
enum Move {
    Read(bool, u8),
    Write(bool, u8),
    Cancel(bool),
    Exit(u8),
}

fn moves() -> impl Strategy<Value = Vec<Move>> {
    let one = prop_oneof![
        (any::<bool>(), 0..4u8).prop_map(|(side, number)| Move::Read(side, number)),
        (any::<bool>(), 0..4u8).prop_map(|(side, number)| Move::Write(side, number)),
        any::<bool>().prop_map(Move::Cancel),
        (0..4u8).prop_map(Move::Exit),
    ];
    prop::collection::vec(one, 0..40)
}

proptest! {
    /// 標準入力に足した分はどの分け方でも順に読み手に届き、閉じれば終わりになる。待つ者の起こし方と端の合図も、持ち主が生きている時だけ。
    #[test]
    fn what_is_told_reaches_only_the_living(chunks in prop::collection::vec(prop::collection::vec(any::<u8>(), 1..4), 0..6), dead in any::<bool>(), value in any::<bool>()) {
        let mut world = Fake::new();
        let (me, object) = (world.me, world.object);
        let end = world.pipes.open_input();
        for chunk in &chunks {
            prop_assert!(feed_input(&mut world, me, chunk).unwrap());
            world.ask(end, (1, me), None, Work::Read(8));
            let key = world.pipes.joined(end).unwrap().0;
            world.settle(key).unwrap();
            prop_assert_eq!(world.pipes.done.remove(&thread(1)), Some(Done::Read(chunk.clone(), false)));
        }
        close_input(&mut world, me).unwrap();
        world.pipes.waiters.asleep.insert(thread(2), Waiter { process: me, signal: object, name: 9 });
        if dead {
            world.dead.insert(me);
        } else {
            stir(&mut world, &9).unwrap();
            prop_assert_eq!(world.pipes.waiters.told.len(), 1);
        }
        let (told, posted) = (world.signals.len(), world.posted.len());
        let lamp = world.lamp(false);
        light(&mut world, lamp, u64::from(value)).unwrap();
        prop_assert_eq!(world.signals.len() > told, !dead);
        let later = Later { port: Some(Binding { port: PortKey::new(1, world.event), key: 2 }), ..world.later(end, LinkKey::new(0), 0x3000) };
        if !dead {
            let result = deliver(&mut world, me, &later, Done::Wrote(chunks.len())).unwrap();
            report(&mut world, (me, me), &later, result).unwrap();
            prop_assert_eq!(world.posted.len(), posted.wrapping_add(1));
        }
    }

    /// どの順に読み書きし、取り消し、スレッドが終わっても、非同期の要求は OVERLAPPED ごとに一度だけ知らされるか、まだ待っている。
    #[test]
    fn no_request_is_lost_or_told_twice(moves in moves()) {
        let mut world = Fake::new();
        let (key, server, client) = world.joined();
        let me = world.me;
        let mut asked = 0u32;
        for step in moves {
            match step {
                Move::Read(side, number) | Move::Write(side, number) => {
                    let work = if matches!(step, Move::Read(..)) { Work::Read(4) } else { Work::Write(vec![number; 3]) };
                    let end = if side { server } else { client };
                    asked = asked.wrapping_add(1);
                    let later = world.later(end, key, asked.wrapping_mul(0x200));
                    world.ask(end, (u32::from(number), me), Some(later), work);
                    world.settle(key).unwrap();
                }
                Move::Cancel(side) => {
                    cancel(&mut world, if side { server } else { client }, (me, me), Which::All).unwrap();
                }
                Move::Exit(number) => thread_exited(&mut world, me, thread(u32::from(number))).unwrap(),
            }
        }
        let told = u32::try_from(world.released.len()).unwrap();
        let waiting = u32::try_from(world.pipes.askers.len()).unwrap();
        // 終わったスレッドの要求は取り消して知らせるので、残りは待っているものだけ。
        prop_assert_eq!(told.wrapping_add(waiting), asked);
        close(&mut world, me, client).unwrap();
        close(&mut world, me, server).unwrap();
        prop_assert!(world.pipes.askers.is_empty());
        prop_assert_eq!(u32::try_from(world.released.len()).unwrap(), asked.wrapping_add(2));
    }
}
