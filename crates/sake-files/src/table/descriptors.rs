//! 記述子を開く・閉じる・引く。

use sake_net_core::inet::attempts::{Attempt, Unreached};
use sake_net_core::inet::streams::{Arrived, Parting};

use crate::{Answer, Failure};
use crate::descriptors::Unnamed;
use crate::interest::Side;
use crate::tree::Held;

use super::{BAD, Description, Descriptor, Descriptors, Opened, Table, Target};
use super::kinds::Bound;
use super::status::Access;

impl Table {
    /// 今のプロセスの記述子の表の大きさ。
    pub(crate) const fn held_size(&self) -> u32 {
        self.descriptors.size()
    }

    /// 空いている記述子 `fd` に `target` を開く。
    #[flux_rs::spec(fn(&mut Self, i32, Target, Opened, bool) -> Result<u64, Failure>)]
    pub(crate) fn open(&mut self, fd: i32, target: Target, opened: Opened, close_on_exec: bool) -> Answer<u64> {
        let description = self.fresh()?;
        self.descriptions.insert(description, Description { target, offset: 0, opened, holders: 1 });
        self.descriptors.hold(fd);
        self.descriptors.0.insert(fd, Descriptor { description, close_on_exec });
        self.changes = self.changes.saturating_add(1);
        Ok(description)
    }

    /// 記述子の指すものが変わった回数。
    pub(crate) const fn changes(&self) -> u64 {
        self.changes
    }

    /// 記述子の無いプロセスが終わったことも、変化に数える。
    pub(crate) const fn touch(&mut self) {
        self.changes = self.changes.saturating_add(1);
    }

    /// 今のプロセスの記述子の数。
    pub(crate) fn count(&self) -> usize {
        self.descriptors.count()
    }

    /// 今のプロセスの記述子の、番号と開いた先と向き。
    pub(crate) fn held(&self) -> Answer<Vec<(i32, Held, Access)>> {
        self.held_by(&self.descriptors)
    }

    /// `descriptors` の番号と開いた先と向き。
    pub(crate) fn held_by(&self, descriptors: &Descriptors) -> Answer<Vec<(i32, Held, Access)>> {
        let mut list = Vec::new();
        for (fd, descriptor) in &descriptors.0 {
            let id = descriptor.description;
            let description = self.descriptions.get(&id).ok_or(Failure::Broken("記述子の指すものが無い"))?;
            let access = description.opened.access;
            let held = match description.target {
                Target::Node(node) | Target::Fifo { node, .. } | Target::Terminal { node, .. } => Held::Node { node, description: id },
                Target::PipeRead(pipe) | Target::PipeWrite(pipe) => Held::Unnamed(Unnamed::Pipe(pipe)),
                Target::Outside(number) => Held::Unnamed(Unnamed::Outside { number, access }),
                Target::Socket(id) | Target::Inet(id) | Target::Route(id) => Held::Unnamed(Unnamed::Socket(id)),
                Target::Counter(id) => Held::Unnamed(self.counter_state(id)?.unnamed()),
                Target::Watcher(_) => Held::Unnamed(Unnamed::Watcher),
                Target::Notifier(_) => Held::Unnamed(Unnamed::Notifier),
                Target::Ring(id) => Held::Unnamed(Unnamed::Ring(id)),
                Target::Process(_) => Held::Unnamed(Unnamed::Process),
                Target::Listener(_) => Held::Unnamed(Unnamed::Listener),
            };
            list.push((*fd, held, access));
        }
        Ok(list)
    }

    /// パイプの権限。
    pub(crate) fn pipe_mode(&self, id: u64) -> Answer<u16> {
        self.pipes.get(&id).map(|pipe| pipe.mode).ok_or(Failure::Broken("パイプが無い"))
    }

    /// `target` がパイプなら、両側の開き方を数え直す。
    pub(crate) fn recount(&mut self, target: Target) {
        let (Target::PipeRead(id) | Target::PipeWrite(id)) = target else { return };
        let (read, write) = self.sides(id);
        if let Some(pipe) = self.pipes.get_mut(&id) {
            (pipe.read, pipe.write) = (read, write);
        }
    }

    /// 記述子。
    pub(super) fn descriptor(&self, fd: i32) -> Answer<Descriptor> {
        self.descriptors.0.get(&fd).copied().ok_or(BAD)
    }

    /// 記述子の番号の上限。
    pub(crate) fn descriptor_limit(&self) -> u32 {
        match u32::try_from(self.descriptors.3) {
            Ok(limit) => limit,
            Err(std::num::TryFromIntError { .. }) => 0,
        }
    }

    /// 記述子の番号の上限を決める。`i32` に入らない値は、番号の全て。
    pub(crate) fn set_descriptor_limit(&mut self, limit: u64) {
        self.descriptors.3 = match i32::try_from(limit) {
            Ok(limit) => limit,
            Err(std::num::TryFromIntError { .. }) => i32::MAX,
        };
    }

    /// 今の記述子の表の、範囲の鍵の持ち主の番号。
    pub(crate) const fn lock_owner(&self) -> u64 {
        self.descriptors.2
    }

    /// 記述子の指す、開いたものの番号と指す先。名前の指す所だけを開いた記述子は、断る。
    pub(crate) fn holder(&self, fd: i32) -> Answer<(u64, Target)> {
        let target = self.description(fd)?.target;
        Ok((self.descriptor(fd)?.description, target))
    }

    /// 記述子の指す、開いたもの。名前の指す所だけを開いた記述子は、断る。
    pub(crate) fn description(&self, fd: i32) -> Answer<Description> {
        let description = self.located(fd)?;
        if description.opened.access == Access::Path { Err(BAD) } else { Ok(description) }
    }

    /// 記述子の指す、開いたもの。名前の指す所だけを開いた記述子も含む。
    pub(crate) fn located(&self, fd: i32) -> Answer<Description> {
        let id = self.descriptor(fd)?.description;
        self.descriptions.get(&id).copied().ok_or(Failure::Broken("記述子の指すものが無い"))
    }

    /// `held` の表 (無ければ今のプロセスの表) の記述子 `fd` の、開いたものと、exec で閉じる印。開いていなければ `None`。
    pub(crate) fn entry(&self, held: Option<&Descriptors>, fd: i32) -> Answer<Option<(Description, bool)>> {
        let held = match held {
            Some(held) => held,
            None => &self.descriptors,
        };
        let Some(descriptor) = held.0.get(&fd) else { return Ok(None) };
        let description = self.descriptions.get(&descriptor.description).copied().ok_or(Failure::Broken("記述子の指すものが無い"))?;
        Ok(Some((description, descriptor.close_on_exec)))
    }

    /// 記述子の指す、開いたものの番号。
    pub(crate) fn description_id(&self, fd: i32) -> Answer<u64> {
        Ok(self.descriptor(fd)?.description)
    }

    /// 記述子の指す、開いたものを変えるために借りる。
    #[flux_rs::spec(fn(&mut Self, i32) -> Result<&mut Description, Failure>)]
    pub(crate) fn description_mut(&mut self, fd: i32) -> Answer<&mut Description> {
        let id = self.descriptor(fd)?.description;
        let description = self.descriptions.get_mut(&id).ok_or(Failure::Broken("記述子の指すものが無い"))?;
        if description.opened.access == Access::Path { Err(BAD) } else { Ok(description) }
    }

    /// 記述子 `fd` の指す開いたものに、内容の写し `text` を持たせる。
    pub(crate) fn keep(&mut self, fd: i32, text: Vec<u8>) -> Answer<()> {
        let id = self.descriptors.0.get(&fd).ok_or(BAD)?.description;
        self.kept.insert(id, text);
        Ok(())
    }

    /// 記述子 `fd` の指す開いたものの持つ、内容の写し。
    pub(crate) fn kept(&self, fd: i32) -> Option<&[u8]> {
        let id = self.descriptors.0.get(&fd)?.description;
        self.kept.get(&id).map(Vec::as_slice)
    }

    /// 記述子を閉じる。最後の一つなら、開いたものが無くなる。
    #[flux_rs::spec(fn(&mut Self, i32) -> Result<Option<(u64, Target, Access)>, Failure>)]
    pub(crate) fn close(&mut self, fd: i32) -> Answer<Option<(u64, Target, Access)>> {
        let id = self.descriptors.0.remove(&fd).ok_or(BAD)?.description;
        self.changes = self.changes.saturating_add(1);
        if let Some(description) = self.descriptions.get(&id) {
            self.unlock_table(description.target);
        }
        self.drop_holder(id)
    }

    /// 開いたもの `id` を持つものが一つ減る。無くなれば、開いたものを捨てて返す。
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<Option<(u64, Target, Access)>, Failure>)]
    pub(crate) fn drop_holder(&mut self, id: u64) -> Answer<Option<(u64, Target, Access)>> {
        let description = self.descriptions.get_mut(&id).ok_or(Failure::Broken("記述子の指すものが無い"))?;
        description.holders = description.holders.checked_sub(1).ok_or(Failure::Broken("記述子の数が足りない"))?;
        if description.holders != 0 {
            return Ok(None);
        }
        let (target, access) = (description.target, description.opened.access);
        self.descriptions.remove(&id);
        self.kept.remove(&id);
        self.unlock(id, target);
        for interests in self.watchers.values_mut() {
            interests.forget(id);
        }
        self.leave(target);
        Ok(Some((id, target, access)))
    }

    /// 開いたものが一つ無くなったパイプの、両側の開き方を数え直す。両側が無くなればパイプを放す。
    pub(super) fn leave(&mut self, target: Target) {
        let id = match target {
            Target::PipeRead(id) | Target::PipeWrite(id) | Target::Fifo { pipe: id, .. } => id,
            Target::Counter(id) => {
                self.counters.remove(&id);
                return;
            }
            Target::Notifier(id) => {
                self.notifiers.remove(&id);
                return;
            }
            Target::Watcher(id) | Target::Ring(id) => return self.unlist(id),
            Target::Process(id) => return self.unwatch(id),
            Target::Listener(id) => return self.unlisten(id),
            Target::Route(id) => {
                self.routes.remove(&id);
                self.datagrams.close(id);
                return;
            }
            Target::Inet(id) => {
                // (先に送る向きを閉じていれば、閉じても相手には何も届かない)
                let finished_before = self.streams.halves(id).write;
                if let Some(Parting { lingers, finished, told: (peer, arrived) }) = self.streams.close(id) {
                    if !finished_before || matches!(arrived, Arrived::Reset) {
                        self.stir(peer, u32::MAX);
                    }
                    if lingers && let Some(remote) = self.internet_remote(id) {
                        let local = self.internet_local(id);
                        self.ports.linger(id, local, remote, finished);
                    }
                    match arrived {
                        Arrived::End => self.finish_arrived(peer),
                        Arrived::Reset => self.ports.forget_remnant(peer),
                    }
                }
                self.forget(id);
                // (受け付けを待つ接続は切れる)
                for waiting in self.listeners.close(id) {
                    self.stir_far(waiting, u32::MAX);
                    self.streams.abort(waiting);
                    self.forget(waiting);
                }
                // (列の空きを待つ接続は断られる)
                while let Some((client, _)) = self.attempts.waiting_for(id) {
                    self.attempts.set(client, Attempt::Failed { why: Unreached::Refused, told: false });
                    self.stir(client, u32::MAX);
                }
                return;
            }
            Target::Socket(id) => {
                self.sockets.remove(&id);
                let bound = self.bound.remove(&id);
                if let Some(node) = bound.as_ref().and_then(Bound::node) {
                    self.released.push(node);
                }
                let name = bound.map(|bound| bound.path);
                let receiver = self.mail.peer(id);
                self.mail.close(id, name.clone());
                let peer = self.pairs.peer(id);
                self.orphaned.extend(self.pairs.leave(id, name));
                for other in [receiver, peer].into_iter().flatten() {
                    self.stir(other, u32::MAX);
                }
                // (受け付けを待つ接続は切れる)
                for waiting in self.listeners.close(id) {
                    self.sockets.remove(&waiting);
                    let name = self.bound.remove(&waiting).map(|bound| bound.path);
                    let client = self.pairs.peer(waiting);
                    self.orphaned.extend(self.pairs.abandon(waiting, name));
                    if let Some(client) = client {
                        self.stir(client, u32::MAX);
                    }
                }
                return;
            }
            Target::Terminal { number, end, .. } => {
                self.hang_up(number, end);
                return;
            }
            Target::Node(_) | Target::Outside(_) => return,
        };
        let (read, write) = self.sides(id);
        if let Some(pipe) = self.pipes.get_mut(&id) {
            (pipe.read, pipe.write) = (read, write);
        }
        self.pipes.retain(|_, pipe| pipe.read || pipe.write);
        // (閉じた側は、旗を問わずに両側を起こす)
        self.wake(id, Side::Both, u32::MAX);
        let pipes = &self.pipes;
        self.fifos.retain(|_, pipe| pipes.contains_key(pipe));
    }

    /// パイプ `id` を読む向きと書く向きに、開いたものがあるか。
    pub(super) fn sides(&self, id: u64) -> (bool, bool) {
        let mut sides = (false, false);
        for description in self.descriptions.values() {
            match description.target {
                Target::PipeRead(pipe) if pipe == id => sides.0 = true,
                Target::PipeWrite(pipe) if pipe == id => sides.1 = true,
                Target::Fifo { pipe, .. } if pipe == id => {
                    sides.0 |= description.opened.access.reads();
                    sides.1 |= description.opened.access.writes();
                }
                Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Node(_) | Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => {}
            }
        }
        sides
    }
}
