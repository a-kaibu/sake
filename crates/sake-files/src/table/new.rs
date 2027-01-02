//! 番号と、開いた物の作成。

use super::mapped;
use sake_net_core::inet::Ports;
use sake_net_core::inet::attempts::Attempts;
use sake_net_core::inet::datagrams::Datagrams;
use sake_net_core::inet::streams::Streams;
use sake_net_core::local::{Listeners, Mail, Pairs};
use sake_ordered::{BTreeMap, BTreeSet};

use crate::{Answer, Failure, Refusal};
use crate::counter::Counter;
use crate::pidfd::Watched;
use crate::interest::{Interests, Side, Source};
use crate::shown::SocketKind;

use sake_net_core::local::{Ready, Trouble};

use super::held::DIVERTED;
use super::{BAD, Description, Descriptors, Opened, READABLE_NOW, Table, Target, WRITTEN_OUT};
use super::kinds::Socket;
use super::status::{Access, Status};

impl Table {
    /// 開いたものの無い表。
    pub(crate) const fn new(limit: i32) -> Table {
        Table { raised: Vec::new(), notifications: BTreeMap::new(), starved: BTreeSet::new(), mappings: mapped::Mappings::empty(), descriptions: BTreeMap::new(), kept: BTreeMap::new(), descriptors: Descriptors(BTreeMap::new(), 0, 0, limit), pipes: BTreeMap::new(), sockets: BTreeMap::new(), internet: BTreeMap::new(), ports: Ports::new(), streams: Streams::new(), datagrams: Datagrams::new(), owners: BTreeMap::new(), attempts: Attempts::new(), linked: BTreeMap::new(), pairs: Pairs::new(), mail: Mail::new(), hosted: Vec::new(), routes: BTreeMap::new(), counters: BTreeMap::new(), pending_signals: 0, notifiers: BTreeMap::new(), held: Vec::new(), rings: BTreeMap::new(), watched_processes: BTreeMap::new(), listening: BTreeMap::new(), terminals: BTreeMap::new(), unplugged: Vec::new(), watchers: BTreeMap::new(), networked: None, remote: Vec::new(), bound: BTreeMap::new(), released: Vec::new(), orphaned: Vec::new(), names: 0, listeners: Listeners::new(), fifos: BTreeMap::new(), next: 0, changes: 0, diverted: false, locks: crate::lock::Locks::new(), records: crate::lock::Records::new(), noted: crate::lock::Noted::new() }
    }

    /// 記述子の番号の上限か (その番号は使えない)。
    pub(crate) const fn is_number(&self, fd: i32) -> bool {
        0 <= fd && fd < self.descriptors.3
    }

    /// `from` 以上の、空いている最も小さい番号。
    pub(crate) fn lowest(&self, from: i32) -> Answer<i32> {
        if self.diverted && !self.descriptors.0.contains_key(&DIVERTED) {
            return Ok(DIVERTED);
        }
        (from.max(0)..self.descriptors.3).find(|fd| !self.descriptors.0.contains_key(fd)).ok_or(Failure::Refused(Refusal::TooManyOpen))
    }

    /// 使っていない番号 (開いたものかパイプ)。
    #[flux_rs::spec(fn(&mut Self) -> Result<u64, Failure>)]
    pub(crate) fn fresh(&mut self) -> Answer<u64> {
        let id = self.next;
        self.next = id.checked_add(1).ok_or(Failure::Broken("番号を使い切った"))?;
        Ok(id)
    }

    /// 空いている記述子に、`kind` の相手の無いソケットを開く。
    #[flux_rs::spec(fn(&mut Self, SocketKind, Status, bool) -> Result<i32, Failure>)]
    pub(crate) fn socket(&mut self, kind: SocketKind, status: Status, close_on_exec: bool) -> Answer<i32> {
        let fd = self.lowest(0)?;
        let id = self.fresh()?;
        self.open(fd, Target::Socket(id), Opened { access: Access::ReadWrite, status, written: false, kept: 0 }, close_on_exec)?;
        self.sockets.insert(id, Socket::new(kind));
        if kind == SocketKind::Datagram {
            self.mail.open(id);
        }
        Ok(fd)
    }

    /// 空いている記述子に、数を数える口を開く。
    #[flux_rs::spec(fn(&mut Self, Counter, Status, bool) -> Result<i32, Failure>)]
    pub(crate) fn counter(&mut self, counter: Counter, status: Status, close_on_exec: bool) -> Answer<i32> {
        let fd = self.lowest(0)?;
        let id = self.fresh()?;
        self.open(fd, Target::Counter(id), Opened { access: Access::ReadWrite, status, written: false, kept: 0 }, close_on_exec)?;
        self.counters.insert(id, counter);
        Ok(fd)
    }

    /// 空いている記述子に、何も見張らないファイルの見張りを開く。Linux と同じく読むだけの向き。
    pub(crate) fn notifier(&mut self, status: Status, close_on_exec: bool) -> Answer<(i32, u64)> {
        let fd = self.lowest(0)?;
        let id = self.fresh()?;
        self.open(fd, Target::Notifier(id), Opened { access: Access::Read, status, written: false, kept: 0 }, close_on_exec)?;
        self.notifiers.insert(id, false);
        Ok((fd, id))
    }

    /// 空いている記述子に、プロセスを指す記述子を開く。
    pub(crate) fn watched(&mut self, watched: Watched, status: Status) -> Answer<i32> {
        let fd = self.lowest(0)?;
        let id = self.fresh()?;
        self.open(fd, Target::Process(id), Opened { access: Access::ReadWrite, status, written: false, kept: 0 }, true)?;
        self.watched_processes.insert(id, watched);
        Ok(fd)
    }

    /// 見張り `id` の、待たずにできること。
    pub(crate) fn notifier_ready(&self, id: u64) -> Answer<Ready> {
        let read = *self.notifiers.get(&id).ok_or(Failure::Broken("見張りが無い"))?;
        Ok(Ready { read, write: false, ended: false, unread: false, banded: false, shut: false, urgent: false })
    }

    /// 開いている見張りの全て。
    pub(crate) fn notifiers(&self) -> Vec<u64> {
        let mut ids = Vec::new();
        for id in self.notifiers.keys() {
            ids.push(*id);
        }
        ids
    }

    /// 見張り `id` に知らせが有るかを覚え、新しく届いていれば起こす。
    pub(crate) fn fill_notifier(&mut self, id: u64, readable: bool, arrived: bool) {
        if let Some(held) = self.notifiers.get_mut(&id) {
            *held = readable;
        }
        if arrived {
            self.wake(id, Side::Both, READABLE_NOW);
        }
    }

    /// 空いている記述子に、何も見張らない epoll を開く。
    pub(crate) fn watcher(&mut self, status: Status, close_on_exec: bool) -> Answer<i32> {
        let fd = self.lowest(0)?;
        let id = self.fresh()?;
        self.open(fd, Target::Watcher(id), Opened { access: Access::ReadWrite, status, written: false, kept: 0 }, close_on_exec)?;
        self.watchers.insert(id, Interests::default());
        Ok(fd)
    }

    pub(crate) fn interests(&self, id: u64) -> Answer<&Interests> {
        self.watchers.get(&id).ok_or(Failure::Broken("epoll が無い"))
    }

    pub(crate) fn interests_mut(&mut self, id: u64) -> Answer<&mut Interests> {
        self.watchers.get_mut(&id).ok_or(Failure::Broken("epoll が無い"))
    }

    /// 記述子 `fd` の指す開いたものの番号。
    pub(crate) fn number_of(&self, fd: i32) -> Answer<u64> {
        Ok(self.descriptors.0.get(&fd).ok_or(BAD)?.description)
    }

    /// 番号 `id` の開いたもの。
    pub(crate) fn held_open(&self, id: u64) -> Answer<&Description> {
        self.descriptions.get(&id).ok_or(Failure::Broken("記述子の指すものが無い"))
    }

    /// 番号 `object` のパイプか数える口の、`side` の側を `bits` で起こす。
    pub(crate) fn wake(&mut self, object: u64, side: Side, bits: u32) {
        for interests in self.watchers.values_mut() {
            interests.wake(Source { object, side }, bits);
        }
    }

    /// ソケット `id` を起こす。
    pub(crate) fn stir(&mut self, id: u64, bits: u32) {
        self.wake(id, Side::Both, bits);
    }

    /// `AF_UNIX` の流れのソケット `id` の相手を起こす。
    pub(crate) fn stir_peer(&mut self, id: u64, bits: u32) {
        if let Some(peer) = self.pairs.peer(id) {
            self.stir(peer, bits);
        }
    }

    /// `AF_UNIX` の流れのソケット `id` が `taken` バイトを読んだ。読んだのなら、送る側の相手を起こす。
    pub(crate) fn drained(&mut self, id: u64, taken: usize) {
        if taken > 0 {
            self.stir_peer(id, WRITTEN_OUT);
            if let Some(peer) = self.pairs.peer(id)
                && self.pairs.ready(peer).is_ok_and(|ready| ready.write)
            {
                self.supplied(peer);
            }
        }
    }

    /// `AF_INET` の流れのソケット `id` の相手を起こす。
    pub(crate) fn stir_far(&mut self, id: u64, bits: u32) {
        if let Some(peer) = self.streams.peer(id) {
            self.stir(peer, bits);
        }
    }

    /// `AF_INET` の流れのソケット `id` が読む。詰まっていた送る側の相手に空きができれば、起こす。
    pub(crate) fn take_stream(&mut self, id: u64, out: &mut [u8]) -> Result<usize, Trouble> {
        let full = self.streams.peer(id).is_some_and(|peer| self.streams.ready(peer).is_ok_and(|ready| !ready.write));
        let taken = self.streams.take(id, out)?;
        if full && self.streams.peer(id).is_some_and(|peer| self.streams.ready(peer).is_ok_and(|ready| ready.write)) {
            self.stir_far(id, WRITTEN_OUT);
        }
        if taken > 0
            && let Some(peer) = self.streams.peer(id)
            && self.streams.ready(peer).is_ok_and(|ready| ready.write)
        {
            self.supplied(peer);
        }
        Ok(taken)
    }

    pub(crate) fn counter_mut(&mut self, id: u64) -> Answer<&mut Counter> {
        self.counters.get_mut(&id).ok_or(Failure::Broken("数を数える口が無い"))
    }

    pub(crate) fn counter_state(&self, id: u64) -> Answer<Counter> {
        self.counters.get(&id).copied().ok_or(Failure::Broken("数を数える口が無い"))
    }
}
