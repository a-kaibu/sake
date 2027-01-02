//! epoll の記述子と、その見張る物。

use sake_num::{Absent, OrAbsent as _};

use crate::interest::{Interest, Key, Side, Source};
use crate::shown::Device;
use crate::store::Store;
use crate::table::{Status, Target};
use crate::tree::Body;
use crate::{Answer, Files, Ready, Refusal};

/// epoll と、それが見張る記述子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Watch {
    /// epoll の記述子。
    pub epoll: i32,
    /// 見張る記述子。
    pub fd: i32,
}

/// 見張ることのできる記述子か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Watchable {
    /// パイプ、数える口、`AF_UNIX` と `AF_INET` のソケット、呼ぶ側の持つ口。
    Yes,
    /// Linux が見張れないと断るもの (ファイル、ディレクトリ、`/dev/null` など)。
    Never,
    /// sake がまだ起こされたことを知らないもの (netlink のソケット、端末、`/proc`、他の epoll)。
    Unheld,
}

/// 呼ぶ側の口に起きたこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stirred {
    /// 口の番号。
    pub outside: u32,
    /// 起きたことの旗。
    pub bits: u32,
}

/// 今起きていることを、旗にするもの。
#[derive(Clone, Copy, Debug)]
pub enum Happening {
    /// この表の持つもの。
    Held {
        /// 読み書きできるか。
        ready: Ready,
        /// 数える口か。
        counter: bool,
    },
    /// 呼ぶ側の持つ口の番号。起きていることは呼ぶ側が知る。
    Outside(u32),
    /// 輪の番号。輪の様子は分け合うメモリにあり、呼ぶ側が知る。
    Ring(u64),
}

impl<S: Store> Files<S> {
    /// 何も見張らない epoll を、空いている記述子に開く。
    ///
    /// # 契約
    /// - 拒む: 空いた記述子が無ければ `Refusal::TooManyOpen`
    /// - 後: 開いた記述子 @test(processes_behave_like_linux)
    pub fn epoll_open(&mut self, close_on_exec: bool) -> Answer<i32> {
        self.table.watcher(Status::NONE, close_on_exec)
    }

    /// 記述子が epoll か。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: epoll なら真 @test(processes_behave_like_linux)
    pub fn is_epoll(&self, fd: i32) -> Answer<bool> {
        Ok(matches!(self.table.description(fd)?.target, Target::Watcher(_)))
    }

    /// 記述子 `fd` を見張れるか。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 指すものの種類で決まる @test(processes_behave_like_linux)
    pub fn watchable(&self, fd: i32) -> Answer<Watchable> {
        Ok(match self.table.description(fd)?.target {
            Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Counter(_) | Target::Notifier(_) | Target::Process(_) | Target::Listener(_) | Target::Socket(_) | Target::Inet(_) | Target::Outside(_) | Target::Terminal { .. } | Target::Ring(_) => Watchable::Yes,
            Target::Node(id) => match self.tree.node(id)?.body {
                Body::File | Body::Directory(_) | Body::Device(Device::Null | Device::Zero | Device::Full) | Body::Namespace(_) => Watchable::Never,
                Body::Link(_) | Body::Magic(_) | Body::Device(Device::Random | Device::Urandom | Device::Ptmx | Device::Tty | Device::Terminal(_) | Device::KernelLog) | Body::Fifo | Body::Socket | Body::Told(_) => Watchable::Unheld,
            },
            Target::Route(_) | Target::Watcher(_) => Watchable::Unheld,
        })
    }

    /// epoll `epoll` が記述子 `fd` を見張っているか。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、epoll でなければ `Refusal::Invalid`
    /// - 後: 登録があれば真 @test(processes_behave_like_linux)
    pub fn epoll_holds(&self, Watch { epoll, fd }: Watch) -> Answer<bool> {
        let key = self.watched_key(fd)?;
        Ok(self.table.interests(self.epoll_number(epoll)?)?.holds(key))
    }

    /// `fd` の見張りを足すか替える。`happening` は、今起きていることの旗。
    ///
    /// # 契約
    /// - 拒む: [`Files::epoll_holds`] と同じ。見張れない記述子なら `Refusal::Invalid`
    /// - 後: 今起きていれば、起きた物の列に入る @test(processes_behave_like_linux)
    pub fn epoll_set<F: Fn(Happening) -> u32>(&mut self, Watch { epoll, fd }: Watch, interest: Interest, happening: F) -> Answer<()> {
        let (number, key) = (self.epoll_number(epoll)?, self.watched_key(fd)?);
        let source = self.source(key.description)?;
        let now = happening(self.happening(key.description)?);
        self.table.interests_mut(number)?.set(key, source, interest, now);
        Ok(())
    }

    /// `fd` の見張りを解く。
    ///
    /// # 契約
    /// - 拒む: [`Files::epoll_holds`] と同じ
    /// - 後: 登録は無い @test(processes_behave_like_linux)
    pub fn epoll_delete(&mut self, Watch { epoll, fd }: Watch) -> Answer<()> {
        let (number, key) = (self.epoll_number(epoll)?, self.watched_key(fd)?);
        self.table.interests_mut(number)?.remove(key);
        Ok(())
    }

    /// 起きた物を `most` 個まで取り出す。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、epoll でなければ `Refusal::Invalid`
    /// - 後: 起きた順の、旗と値 @test(processes_behave_like_linux)
    pub fn epoll_harvest<F: Fn(Happening) -> u32>(&mut self, epoll: i32, most: usize, happening: F) -> Answer<Vec<Interest>> {
        let number = self.epoll_number(epoll)?;
        let now = self.happenings(number, happening)?;
        Ok(self.table.interests_mut(number)?.harvest(most, |key| now.get(&key.description).copied().absent(Absent::NotFound, 0)))
    }

    /// epoll `epoll` が呼ぶ側の口 `outside` を見張るときに頼んだ旗の和。見張っていなければ `None`。
    ///
    /// # 契約
    /// - 拒む: [`Files::epoll_harvest`] と同じ
    /// - 後: 登録の旗の和 @test(sake-files epoll::tests::an_outside_port_is_watched)
    pub fn epoll_asks(&self, epoll: i32, outside: u32) -> Answer<Option<u32>> {
        Ok(self.table.interests(self.epoll_number(epoll)?)?.asked(beyond(outside)))
    }

    /// 呼ぶ側の口 `outside` に `bits` が起きた。見張る epoll の列に入れる。
    ///
    /// # 契約
    /// - 後: `bits` を頼んだ登録が列に入る @test(sake-files epoll::tests::an_outside_port_is_watched)
    pub fn epoll_arrived(&mut self, Stirred { outside, bits }: Stirred) {
        let from = beyond(outside);
        self.table.wake(from.object, from.side, bits);
    }

    /// epoll の記述子が読めるか (起きた物があるか)。
    ///
    /// # 契約
    /// - 拒む: [`Files::epoll_harvest`] と同じ
    /// - 後: 取り出せる物があれば真 @test(processes_behave_like_linux)
    pub fn epoll_pending<F: Fn(Happening) -> u32>(&self, epoll: i32, happening: F) -> Answer<bool> {
        let number = self.epoll_number(epoll)?;
        let now = self.happenings(number, happening)?;
        Ok(self.table.interests(number)?.pending(|key| now.get(&key.description).copied().absent(Absent::NotFound, 0)))
    }

    /// epoll の見張る開いたものごとの、今起きていること。
    fn happenings<F: Fn(Happening) -> u32>(&self, number: u64, happening: F) -> Answer<sake_ordered::BTreeMap<u64, u32>> {
        let mut now = sake_ordered::BTreeMap::new();
        for description in self.table.interests(number)?.descriptions() {
            now.insert(description, happening(self.happening(description)?));
        }
        Ok(now)
    }

    fn epoll_number(&self, fd: i32) -> Answer<u64> {
        match self.table.description(fd)?.target {
            Target::Watcher(id) => Ok(id),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Outside(_) | Target::Counter(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => Err(Refusal::Invalid.into()),
        }
    }

    fn watched_key(&self, fd: i32) -> Answer<Key> {
        Ok(Key { description: self.table.number_of(fd)?, fd })
    }

    /// 開いたもの `description` を起こすもの。
    pub(crate) fn source(&self, description: u64) -> Answer<Source> {
        let held = self.table.held_open(description)?;
        Ok(match held.target {
            Target::PipeRead(object) => Source { object, side: Side::Read },
            Target::PipeWrite(object) => Source { object, side: Side::Write },
            Target::Fifo { pipe, .. } => Source { object: pipe, side: match (held.opened.access.reads(), held.opened.access.writes()) {
                (true, false) => Side::Read,
                (false, true) => Side::Write,
                (true, true) | (false, false) => Side::Both,
            } },
            Target::Counter(object) | Target::Notifier(object) | Target::Process(object) | Target::Listener(object) | Target::Socket(object) | Target::Inet(object) | Target::Ring(object) => Source { object, side: Side::Both },
            Target::Outside(outside) => beyond(outside),
            Target::Terminal { number, .. } => Source { object: self.table.terminal_object(number)?, side: Side::Both },
            Target::Node(_) | Target::Route(_) | Target::Watcher(_) => return Err(Refusal::Invalid.into()),
        })
    }

    fn happening(&self, description: u64) -> Answer<Happening> {
        let held = self.table.held_open(description)?;
        if let Target::Outside(outside) = held.target {
            return Ok(Happening::Outside(outside));
        }
        // (輪の様子は分け合うメモリにあり、OS の層が知る)
        if let Target::Ring(number) = held.target {
            return Ok(Happening::Ring(number));
        }
        let counter = matches!(held.target, Target::Counter(_));
        Ok(Happening::Held { ready: self.ready_of(held)?, counter })
    }
}

/// 呼ぶ側の口の起こすもの。
fn beyond(outside: u32) -> Source {
    Source { object: u64::from(outside), side: Side::Outside }
}

#[cfg(test)]
mod tests;
