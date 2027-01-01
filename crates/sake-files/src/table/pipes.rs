//! パイプと FIFO の読み書き。

use sake_net_core::local::Ready;
use sake_num::{Absent, OrAbsent as _};

use crate::{Answer, Case, Failure, Manner, Refusal, Rules};
use crate::interest::Side;
use crate::pipe::{Pipe, Room};
use crate::shown::{Shown, SocketKind};
use crate::times::{Time, Times, Touch};
use crate::tree::NodeId;

use super::{BAD, Descriptor, Descriptors, FIRST_SIZE, Opened, READABLE_NOW, Table, Target, WRITTEN_OUT};
use super::status::{Access, Status};

impl Table {
    /// 名前つきパイプ `node` を読む向きに開いたものがあるか。
    pub(crate) fn is_read(&self, node: NodeId) -> bool {
        self.fifos.get(&node).and_then(|id| self.pipes.get(id)).is_some_and(|pipe| pipe.read)
    }

    /// 名前つきパイプ `node` を `access` の向きに開くものの指す先を作る。続けて [`Table::open`] で開く。
    #[flux_rs::spec(fn(&mut Self, NodeId, Access, Time) -> Result<Target, Failure>)]
    pub(crate) fn join(&mut self, node: NodeId, access: Access, now: Time) -> Answer<Target> {
        let id = if let Some(id) = self.fifos.get(&node) { *id } else {
            let id = self.fresh()?;
            let mut pipe = Pipe::new(now);
            (pipe.read, pipe.write) = (false, false);
            self.pipes.insert(id, pipe);
            self.fifos.insert(node, id);
            id
        };
        let pipe = self.pipes.get_mut(&id).ok_or(Failure::Broken("パイプが無い"))?;
        let quiet = match (access.reads(), access.writes()) {
            (true, false) if !pipe.write => pipe.writers,
            (false, true) if !pipe.read => pipe.readers,
            _ => u64::MAX,
        };
        if access.reads() {
            (pipe.read, pipe.readers) = (true, pipe.readers.saturating_add(1));
        }
        if access.writes() {
            (pipe.write, pipe.writers) = (true, pipe.writers.saturating_add(1));
        }
        Ok(Target::Fifo { node, pipe: id, quiet })
    }

    /// 名前つきパイプの相手が、居るか、開いた後に一度でも来たか。他のものは常に真。
    pub(crate) fn partnered(&self, fd: i32) -> Answer<bool> {
        let description = self.description(fd)?;
        let Target::Fifo { pipe, quiet, .. } = description.target else { return Ok(true) };
        let pipe = self.pipes.get(&pipe).ok_or(Failure::Broken("パイプが無い"))?;
        Ok(match (description.opened.access.reads(), description.opened.access.writes()) {
            (true, false) => pipe.write || pipe.writers != quiet,
            (false, true) => pipe.read || pipe.readers != quiet,
            _ => true,
        })
    }

    /// パイプか名前つきパイプを指す記述子なら、入っているバイト数。
    pub(crate) fn queued(&self, fd: i32) -> Option<usize> {
        match self.description(fd).ok()?.target {
            Target::PipeRead(id) | Target::PipeWrite(id) | Target::Fifo { pipe: id, .. } => self.pipes.get(&id).map(Pipe::waiting),
            Target::Socket(id) => self.mail.waiting(id).or_else(|| self.pairs.waiting(id)),
            Target::Inet(id) if self.streams.holds(id) => Some(self.streams.waiting(id)),
            // (伝文は先頭の一つの長さ。無ければ 0)
            Target::Inet(id) => (self.internet.get(&id)?.kind == SocketKind::Datagram).then(|| self.datagrams.front(id).map(|datagram| datagram.data.len()).absent(Absent::Empty, 0)),
            Target::Route(id) => Some(self.datagrams.front(id).map(|datagram| datagram.data.len()).absent(Absent::Empty, 0)),
            Target::Node(_) | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Terminal { .. } => None,
        }
    }

    /// 名前つきパイプを読む向きの様子。書く側が一度も来ていないうちは、終わりを知らせない。
    pub(crate) fn fifo_ready(&self, id: u64, quiet: u64, access: Access, rules: &Rules) -> Answer<Ready> {
        let pipe = self.pipes.get(&id).ok_or(Failure::Broken("パイプが無い"))?;
        let read = access.reads() && pipe.waiting() > 0;
        let ended = access.reads() && !pipe.write && pipe.writers != quiet;
        let write = access.writes() && pipe.free(rules.pipe)? > 0;
        let unread = access.writes() && !pipe.read;
        Ok(Ready { read, write, ended, unread, banded: false, shut: false, urgent: false })
    }

    /// 空いている番号 `to` で、`fd` の開いたものを分け合う。
    #[flux_rs::spec(fn(&mut Self, i32, i32, bool) -> Result<(), Failure>)]
    pub(crate) fn share(&mut self, fd: i32, to: i32, close_on_exec: bool) -> Answer<()> {
        let id = self.descriptor(fd)?.description;
        let description = self.descriptions.get_mut(&id).ok_or(Failure::Broken("記述子の指すものが無い"))?;
        description.holders = description.holders.saturating_add(1);
        self.descriptors.hold(to);
        self.descriptors.0.insert(to, Descriptor { description: id, close_on_exec });
        self.changes = self.changes.saturating_add(1);
        Ok(())
    }

    /// 番号が開いているか。
    pub(crate) fn is_open(&self, fd: i32) -> bool {
        self.descriptors.0.contains_key(&fd)
    }

    /// `first` から `last` までの開いている記述子。
    pub(crate) fn between(&self, first: i32, last: i32) -> Vec<i32> {
        if first > last { Vec::new() } else { self.descriptors.0.range(first..=last).map(|(fd, _)| *fd).collect() }
    }

    /// `exec` で閉じるか。
    pub(crate) fn closes_on_exec(&self, fd: i32) -> Answer<bool> {
        Ok(self.descriptor(fd)?.close_on_exec)
    }

    /// `exec` で閉じるかを決める。
    #[flux_rs::spec(fn(&mut Self, i32, bool) -> Result<(), Failure>)]
    pub(crate) fn set_close_on_exec(&mut self, fd: i32, close: bool) -> Answer<()> {
        self.descriptors.0.get_mut(&fd).ok_or(BAD)?.close_on_exec = close;
        Ok(())
    }

    /// パイプを作り、読む側と書く側を開く。
    #[flux_rs::spec(fn(&mut Self, Time) -> Result<(i32, i32), Failure>)]
    pub(crate) fn pipe(&mut self, now: Time) -> Answer<(i32, i32)> {
        let read = self.lowest(0)?;
        let write = self.lowest(read.saturating_add(1))?;
        let id = self.fresh()?;
        self.pipes.insert(id, Pipe::new(now));
        let opened = |access| Opened { access, status: Status::NONE, written: false, kept: 0 };
        self.open(read, Target::PipeRead(id), opened(Access::Read), false)?;
        self.open(write, Target::PipeWrite(id), opened(Access::Write), false)?;
        Ok((read, write))
    }

    /// パイプの様子。
    pub(crate) fn pipe_state(&self, id: u64) -> Answer<Shown> {
        let pipe = self.pipes.get(&id).ok_or(Failure::Broken("パイプが無い"))?;
        Ok(Shown::Pipe { number: id, mode: pipe.mode, waiting: pipe.waiting(), times: pipe.times })
    }

    /// パイプの権限を変える。
    #[flux_rs::spec(fn(&mut Self, u64, u16, Time) -> Result<(), Failure>)]
    pub(crate) fn set_pipe_mode(&mut self, id: u64, mode: u16, now: Time) -> Answer<()> {
        let pipe = self.pipes.get_mut(&id).ok_or(Failure::Broken("パイプが無い"))?;
        pipe.mode = mode;
        pipe.times.changed = now;
        Ok(())
    }

    /// パイプの時刻を変える。
    #[flux_rs::spec(fn(&mut Self, u64, Touch, Time) -> Result<(), Failure>)]
    pub(crate) fn touch_pipe(&mut self, id: u64, touch: Touch, now: Time) -> Answer<()> {
        self.pipes.get_mut(&id).ok_or(Failure::Broken("パイプが無い"))?.times.touch(touch, now);
        Ok(())
    }

    /// macOS の fstat が示すパイプの時刻: 読む側は最後に読んだ時、書く側は作った時が読んだ時刻。内容と状態を変えた時刻は
    /// 最後に書いた時で、作った時刻は無い。
    pub(crate) fn pipe_times(&self, id: u64, reader: bool) -> Answer<Times> {
        let pipe = self.pipes.get(&id).ok_or(Failure::Broken("パイプが無い"))?;
        let accessed = if reader { pipe.times.accessed } else { pipe.times.born };
        Ok(Times { accessed, modified: pipe.times.modified, changed: pipe.times.modified, born: Time::default() })
    }

    /// パイプを読んだか書いた時刻を残す。
    pub(crate) fn stamp_pipe(&mut self, id: u64, written: bool, now: Time) -> Answer<()> {
        let pipe = self.pipes.get_mut(&id).ok_or(Failure::Broken("パイプが無い"))?;
        if written {
            pipe.times.modified = now;
        } else {
            pipe.times.accessed = now;
        }
        Ok(())
    }

    /// パイプの読む側の様子。
    pub(crate) fn readable(&self, id: u64) -> Answer<Ready> {
        let pipe = self.pipes.get(&id).ok_or(Failure::Broken("パイプが無い"))?;
        Ok(Ready { read: pipe.waiting() > 0, write: false, ended: !pipe.write, unread: false, banded: false, shut: false, urgent: false })
    }

    /// パイプの書く側の様子。
    ///
    /// # 契約
    /// - 拒む: パイプが無ければ内部の食い違い、空きの分からない量が入っていれば、確かめていない使い方として止める
    /// - 後: 空いているページがあれば書け、読む側が無ければそのことも示す @test(pipes_match_linux)
    pub(crate) fn writable(&self, id: u64, rules: &Rules) -> Answer<Ready> {
        let pipe = self.pipes.get(&id).ok_or(Failure::Broken("パイプが無い"))?;
        Ok(Ready { read: false, write: pipe.free(rules.pipe)? > 0, ended: false, unread: !pipe.read, banded: false, shut: false, urgent: false })
    }

    /// パイプから読む。
    #[flux_rs::spec(fn(&mut Self, u64, &mut [u8], &Rules) -> Result<usize, Failure>)]
    pub(crate) fn take(&mut self, id: u64, out: &mut [u8], rules: &Rules) -> Answer<usize> {
        let pipe = self.pipes.get_mut(&id).ok_or(Failure::Broken("パイプが無い"))?;
        if pipe.waiting() == 0 && pipe.write && !out.is_empty() {
            return Err(Refusal::WouldBlock.into());
        }
        let full = pipe.free(rules.pipe).is_ok_and(|free| free == 0);
        let taken = pipe.take(out);
        // (書く側は、一杯だったパイプが空いたときに起きる)
        if full && taken > 0 {
            self.wake(id, Side::Write, WRITTEN_OUT);
        }
        Ok(taken)
    }

    /// パイプの先頭のページに残っている内容を写す。読んだことにはしない。
    #[flux_rs::spec(fn(&Self, u64, &mut [u8]) -> Result<usize, Failure>)]
    pub(crate) fn look(&self, id: u64, out: &mut [u8]) -> Answer<usize> {
        let pipe = self.pipes.get(&id).ok_or(Failure::Broken("パイプが無い"))?;
        if pipe.waiting() == 0 && pipe.write && !out.is_empty() {
            return Err(Refusal::WouldBlock.into());
        }
        Ok(pipe.look(out))
    }

    /// 書けるパイプか。
    pub(super) fn read_pipe(&self, id: u64, rules: &Rules) -> Answer<&Pipe> {
        let pipe = self.pipes.get(&id).ok_or(Failure::Broken("パイプが無い"))?;
        match rules.manner {
            Manner::Xnu if !pipe.read => Err(Failure::Unmeasured(Case::NoReader)),
            Manner::Linux if !pipe.read => Err(Refusal::NoReader.into()),
            Manner::Xnu | Manner::Linux => Ok(pipe),
        }
    }

    /// パイプへ `len` バイトを書くときに、待たずに入る分。
    pub(crate) fn vacancy(&self, id: u64, len: usize, rules: &Rules) -> Answer<Room> {
        self.read_pipe(id, rules)?.vacancy(len, rules.pipe)
    }

    /// パイプへ、ファイルの `at` からのページを並べる。
    #[flux_rs::spec(fn(&mut Self, u64, &[u8], u64, &Rules) -> Result<usize, Failure>)]
    pub(crate) fn lay(&mut self, id: u64, data: &[u8], at: u64, rules: &Rules) -> Answer<usize> {
        let free = self.read_pipe(id, rules)?.free(rules.pipe)?;
        let pipe = self.pipes.get_mut(&id).ok_or(Failure::Broken("パイプが無い"))?;
        let laid = pipe.lay(data, at, free);
        if laid > 0 {
            self.wake(id, Side::Read, READABLE_NOW);
        }
        Ok(laid)
    }

    /// パイプへ書く。`asked` は、頼まれた全体の長さ (ページへの分かれ方はそれで決まる)。
    #[flux_rs::spec(fn(&mut Self, u64, &[u8], usize, &Rules) -> Result<(), Failure>)]
    pub(crate) fn give(&mut self, id: u64, data: &[u8], asked: usize, rules: &Rules) -> Answer<()> {
        if data.is_empty() && rules.manner == Manner::Linux {
            return Ok(());
        }
        let room = self.read_pipe(id, rules)?.vacancy(asked, rules.pipe)?;
        if room.total < data.len() {
            return Err(Refusal::WouldBlock.into());
        }
        let pipe = self.pipes.get_mut(&id).ok_or(Failure::Broken("パイプが無い"))?;
        pipe.push(data, room);
        if !data.is_empty() {
            self.wake(id, Side::Read, READABLE_NOW);
        }
        Ok(())
    }

    /// 木の中の `id` を、書けるように開いたものがあるか。
    pub(crate) fn writes(&self, id: NodeId) -> bool {
        self.descriptions.values().any(|description| description.target == Target::Node(id) && description.opened.access.writes())
    }

    /// 今のプロセスの記述子の写しを作る。写しも、同じ開いたものを分け合う。
    pub(crate) fn duplicate(&mut self) -> Answer<Descriptors> {
        for descriptor in self.descriptors.0.values() {
            let description = self.descriptions.get_mut(&descriptor.description).ok_or(Failure::Broken("記述子の指すものが無い"))?;
            description.holders = description.holders.checked_add(1).ok_or(Failure::Broken("記述子の数が多すぎる"))?;
        }
        let mut copy = self.descriptors.clone();
        // (始めの表は 0 なので、写した表は 1 から)
        copy.2 = self.fresh()?.saturating_add(1);
        // (写す表の大きさは、開いている最も大きい番号から決め直す)
        copy.1 = 0;
        let last = copy.0.keys().next_back().copied();
        if let Some(last) = last {
            let needed = u32::try_from(last).map_err(|_| Failure::Broken("負の記述子"))?.saturating_add(1).next_multiple_of(FIRST_SIZE);
            copy.hold(needed.saturating_sub(1).cast_signed());
        }
        Ok(copy)
    }

    /// 今のプロセスの記述子を `descriptors` にし、前のものを返す。
    pub(crate) const fn replace(&mut self, descriptors: Descriptors) -> Descriptors {
        std::mem::replace(&mut self.descriptors, descriptors)
    }

    /// 開いている記述子の番号。
    pub(crate) fn numbers(&self) -> Vec<i32> {
        self.descriptors.0.keys().copied().collect()
    }

    /// 実行するファイルを替えるときに閉じる記述子。
    pub(crate) fn closing(&self) -> Vec<i32> {
        let mut closing = Vec::new();
        for (fd, descriptor) in &self.descriptors.0 {
            if descriptor.close_on_exec {
                closing.push(*fd);
            }
        }
        closing
    }
}
