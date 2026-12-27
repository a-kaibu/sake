//! パイプの表の試験: 端を作り、つなぎ、頼み、閉じる順を並べて、表と端とつながりが食い違わないことを確かめる。

use core::num::NonZeroU32;

use kome::{InstanceId, ObjectId, ProcessId, SignalMode, SignalSpec, ThreadId};
use proptest::prelude::*;
use sake_winapi::guest::Va;
use sake_winapi::word::Word;

use super::types::{After, Asked, Asker, Lamp, Later, LinkKey, Notice, Quiet, Which, after};
use super::{Asking, Pipes, short};
use crate::sync::EndKey;
use crate::testing;
use crate::wait::handles::Ends as _;

use super::super::codes::PIPE_NOT_CONNECTED;
use super::super::link::{Built, Link, Mode, Side, Work};
use super::super::rights::{Rights, Ways};

type Table = Pipes<u8>;

const BOTH: Rights = Rights::READ_END.with(Rights::WRITE_END);

struct World {
    table: Table,
    process: ProcessId,
    object: ObjectId,
    ends: Vec<EndKey>,
}

fn thread(number: u32) -> ThreadId {
    ThreadId::saved(number, NonZeroU32::MIN, InstanceId::new(1))
}

impl World {
    fn new() -> Self {
        let (mut kernel, process) = testing::process();
        let object = kernel.create_object(process, SignalSpec::new(SignalMode::Keep, 1)).unwrap();
        Self { table: Table::default(), process, object, ends: Vec::new() }
    }

    fn lamp(&self, overlapped: bool) -> Lamp {
        Lamp { object: self.object, process: self.process, overlapped }
    }

    fn serve(&mut self, name: u8, most: u32) -> EndKey {
        let mut family = self.table.nameless();
        family.most = most;
        family.patience = u32::from(name);
        let link = Link::new(Built { message: false, rooms: [8, 8], mode: Mode::default(), serial: true });
        let end = self.table.serve(link, family, Some(name), [8, 8], (BOTH, Some(self.lamp(false))));
        self.ends.push(end);
        end
    }

    fn asker(&self, number: u32, later: Option<Later>) -> Asker {
        Asker { thread: thread(number), process: self.process, signal: Some(self.object), after: None, later }
    }

    fn later(&self, end: EndKey, link: LinkKey, base: u32) -> Later {
        let notice = Notice { base: Va::new(base), event: None, silent: false };
        Later { end, link, notice, buffer: Va::new(0), lamp: self.lamp(true), width: Word::Narrow, port: None, quiet: Quiet::default() }
    }

    /// 表の不変条件。
    fn holds(&self) {
        for end in &self.ends {
            if let Some((key, side, pipe)) = self.table.joined(*end) {
                assert!(matches!(side, Side::Server) == pipe.served || matches!(side, Side::Client));
                assert_eq!(self.table.number(*end), Some(key.number()));
                assert!(self.table.rights(*end).is_ok());
            }
            if !self.table.ends.contains_key(end) {
                assert!(self.table.joined(*end).is_none());
                assert!(self.table.rights(*end).is_err());
                assert_eq!(self.table.number(*end), None);
            }
        }
    }
}

#[test]
fn the_table_keeps_ends_and_links_together() {
    let mut world = World::new();
    let server = world.serve(1, 1);
    let ways = Ways { inward: true, outward: false };
    assert!(world.table.room_for(&1, false, ways).unwrap().is_err());
    assert_eq!(world.table.room_for(&2, false, ways).unwrap(), Ok(None));
    assert_eq!(world.table.vacancy(&1), Some(Ok(())));
    assert!(world.table.vacancy(&2).unwrap().is_err());
    assert_eq!(world.table.patience(&1), Some(1));
    assert!(world.table.free(&2, Rights::WRITE_END).is_err());
    assert!(world.table.free(&1, Rights::READ_END).is_err());
    let key = world.table.free(&1, Rights::WRITE_END).unwrap();
    assert_eq!(world.table.opener(server, Side::Client), Some(Err(crate::error::WinError::code::<1168>())));
    let client = world.table.join(key, Rights::WRITE_END, Some(world.lamp(true))).unwrap();
    world.ends.push(client);
    assert!(world.table.join(LinkKey::new(999), BOTH, None).is_none());
    assert!(world.table.free(&1, Rights::WRITE_END).is_err());
    assert_eq!(world.table.vacancy(&1), None);
    assert_eq!(world.table.opener(client, Side::Client), None);
    world.table.claimed(server, 7);
    world.table.claimed(client, 9);
    world.table.claimed(EndKey::new(999), 9);
    assert_eq!(world.table.opener(client, Side::Server), Some(Ok(7)));
    assert_eq!(world.table.opener(server, Side::Client), Some(Ok(9)));
    assert_eq!(world.table.waited(server, world.process), Some(world.object));
    assert_eq!(world.table.lamp_of(client, world.process), Some(world.object));
    assert_eq!(world.table.lamp(client).map(|lamp| lamp.overlapped), Some(true));
    world.table.seek(client, 5);
    assert_eq!(world.table.extent(client), Some((5, Ok(0))));
    assert_eq!(world.table.told(server, Mode::default(), Asked::Info([1, 2, 3, 4])).unwrap()[3], (4, 1));
    assert_eq!(world.table.told(server, Mode::default(), Asked::State([1, 2])).unwrap()[1], (2, 1));
    assert_eq!(world.table.noticed(client), (None, Quiet::default()));
    world.holds();
}

#[test]
fn requests_are_withdrawn_and_forgotten() {
    let mut world = World::new();
    let server = world.serve(1, 2);
    let (key, _, _) = world.table.joined(server).unwrap();
    for (number, base) in [(1, 0x10), (2, 0x20)] {
        let later = world.later(server, key, base);
        let asker = world.asker(number, Some(later));
        assert!(matches!(world.table.ask(server, asker, Work::Connect), Asking::Asked(..)));
    }
    assert!(world.table.links.get_mut(&key).unwrap().link.settle().is_empty());
    assert!(world.table.busy(server));
    assert_eq!(world.table.waited(server, world.process), None);
    assert_eq!(world.table.requested(thread(1)).len(), 1);
    assert_eq!(world.table.withdraw(server, world.process, Which::Overlapped(Va::new(0x20))).len(), 1);
    assert!(world.table.withdraw(server, world.process, Which::Thread(thread(9))).is_empty());
    let moved = world.table.forget(thread(1));
    assert!(moved.iter().all(|moved| *moved == key));
    assert!(world.table.askers.is_empty());
    assert!(world.table.withdraw(server, world.process, Which::All).is_empty());
    assert!(!world.table.busy(server));
    world.table.closed(server).unwrap();
    assert!(matches!(world.table.ask(server, world.asker(1, None), Work::Connect), Asking::Cut(_)));
    assert!(world.table.closed(server).is_err());
}

#[test]
fn signals_follow_the_measured_table() {
    let table = [
        (Work::Read(1), [None, Some(1)]),
        (Work::Write(Vec::new()), [None, Some(1)]),
        (Work::Flush, [Some(1), None]),
        (Work::Look, [Some(1), Some(1)]),
        (Work::Reshape(Mode::default()), [Some(1), Some(1)]),
        (Work::Peek(1), [Some(1), Some(0)]),
        (Work::Disconnect, [Some(1), Some(0)]),
        (Work::Connect, [Some(1), Some(0)]),
    ];
    let world = World::new();
    for (work, expected) in table {
        assert_eq!([after(false, &work), after(true, &work)], expected, "{work:?}");
        assert_eq!(After::of(world.lamp(true), &work).value, expected[1]);
    }
    assert_eq!(world.lamp(false).held_by(world.process), Some(world.object));
    assert_eq!(short(3).unwrap(), 3);
    assert!(short(usize::MAX).is_err() || usize::BITS <= 32);
}

/// 一手。
#[derive(Clone, Copy, Debug)]
enum Move {
    Serve(u8),
    Join(u8),
    Duplicate(usize),
    Close(usize),
    Input(bool),
    Ask(usize, u8),
}

fn moves() -> impl Strategy<Value = Vec<Move>> {
    let one = prop_oneof![
        (0..3u8).prop_map(Move::Serve),
        (0..3u8).prop_map(Move::Join),
        any::<usize>().prop_map(Move::Duplicate),
        any::<usize>().prop_map(Move::Close),
        any::<bool>().prop_map(Move::Input),
        (any::<usize>(), 0..3u8).prop_map(|(at, name)| Move::Ask(at, name)),
    ];
    prop::collection::vec(one, 0..30)
}

proptest! {
    /// どの順に作り、つなぎ、複製し、閉じても、端の問い合わせはつながりと食い違わない。
    #[test]
    fn the_table_agrees_with_itself(moves in moves()) {
        let mut world = World::new();
        for step in moves {
            match step {
                Move::Serve(name) => {
                    world.serve(name, 8);
                }
                Move::Join(name) => {
                    if let Ok(key) = world.table.free(&name, Rights::WRITE_END) {
                        let client = world.table.join(key, Rights::WRITE_END, None).unwrap();
                        world.ends.push(client);
                    }
                }
                Move::Duplicate(at) => {
                    if let Some(end) = world.ends.get(at.checked_rem(world.ends.len()).unwrap_or(0)).copied() {
                        prop_assert_eq!(world.table.duplicated(end).is_some(), world.table.ends.contains_key(&end));
                    }
                }
                Move::Close(at) => {
                    if let Some(end) = world.ends.get(at.checked_rem(world.ends.len()).unwrap_or(0)).copied() {
                        let open = world.table.ends.contains_key(&end);
                        prop_assert_eq!(world.table.closed(end).is_ok(), open);
                    }
                }
                Move::Ask(at, name) => {
                    let ways = Ways { inward: true, outward: false };
                    prop_assert!(world.table.room_for(&name, false, ways).is_ok());
                    let waiting = world.table.vacancy(&name) == Some(Ok(()));
                    prop_assert_eq!(waiting, world.table.free(&name, Rights::WRITE_END).is_ok());
                    if let Some(end) = world.ends.get(at.checked_rem(world.ends.len()).unwrap_or(0)).copied() {
                        let joined = world.table.joined(end).is_some();
                        world.table.claimed(end, 5);
                        prop_assert!(joined || world.table.opener(end, Side::Server) == Some(Err(PIPE_NOT_CONNECTED)));
                        prop_assert_eq!(world.table.told(end, Mode::default(), Asked::State([1, 2])).is_ok(), joined);
                        world.table.seek(end, 3);
                        prop_assert_eq!(world.table.extent(end).is_some(), world.table.ends.contains_key(&end));
                        prop_assert_eq!(world.table.noticed(end), (None, Quiet::default()));
                    }
                }
                Move::Input(ended) => {
                    let end = if ended { world.table.finished_input(b"ab") } else { world.table.open_input() };
                    world.ends.push(end);
                    prop_assert_eq!(world.table.input_unread(), world.table.input_unread());
                }
            }
            world.holds();
            prop_assert_eq!(world.table.take_outbox(), Vec::new());
        }
        let before = world.table.fresh();
        prop_assert_eq!(world.table.fresh(), before.wrapping_add(1));
    }
}
