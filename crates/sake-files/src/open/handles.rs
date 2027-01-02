//! 開いた記述子の問い合わせと複製と、ソケットとパイプの作成。

use sake_net_core::local;
use sake_net_core::inet::attempts::Attempt;
use sake_net_core::local::Ready;

use crate::{Answer, Case, Failure, Files, Manner, Refusal};
use crate::shown::{Shown, SocketKind, SocketRow};
use crate::store::Store;
use crate::table::{Description, Opened, Status, Target};

use super::Onto;

impl<S: Store> Files<S> {
    /// 開いたものが、待たずに読み書きできるか。外の口は OS の層が調べる。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、外の口か、空きの分からないパイプなら `Failure::Unmeasured`
    /// - 後: 木の中のものはいつも読み書きでき、パイプは入っている量と相手の開き方で決まる @test(files_match_linux)
    pub fn ready(&self, fd: i32) -> Answer<Ready> {
        self.ready_of(&self.table.description(fd)?)
    }

    /// 開いたもの `description` の、今の様子。
    pub(crate) fn ready_of(&self, description: &Description) -> Answer<Ready> {
        match description.target {
            Target::Node(_) => Ok(Ready { read: true, write: true, ended: false, unread: false, banded: false, shut: false, urgent: false }),
            Target::PipeRead(id) => self.table.readable(id),
            Target::PipeWrite(id) => self.table.writable(id, &self.rules),
            Target::Fifo { pipe, quiet, .. } => self.table.fifo_ready(pipe, quiet, description.opened.access, &self.rules),
            Target::Terminal { number, end, .. } => self.table.terminal_ready(number, end),
            // (epoll が読めるかは、見張る物を調べる呼ぶ側が [`Files::epoll_pending`] で知る)
            Target::Outside(_) | Target::Watcher(_) | Target::Ring(_) => Err(Failure::Unmeasured(Case::Outside)),
            Target::Socket(id) if self.table.listening(id) => Ok(Ready { read: self.table.has_pending(id), write: false, ended: false, unread: false, banded: false, shut: false, urgent: false }),
            Target::Socket(id) if self.table.mail().holds(id) => Ok(self.table.mail().ready(id)?),
            Target::Socket(id) if self.table.pairs().holds(id) => Ok(self.table.pairs().ready(id)?),
            Target::Route(id) => Ok(Ready { read: self.table.datagrams().front(id).is_some(), write: true, ended: false, unread: false, banded: true, shut: false, urgent: false }),
            Target::Counter(id) => Ok(self.table.counter_state(id)?.ready(self.table.pending_signals)),
            Target::Notifier(id) => self.table.notifier_ready(id),
            Target::Process(id) => self.table.watched_ready(id),
            Target::Listener(id) => self.table.listening_ready(id),
            Target::Inet(id) if self.table.internet_kind(id)? == SocketKind::Datagram => {
                let (datagrams, shut) = (self.table.datagrams(), self.table.datagrams().shut(id));
                Ok(Ready { read: datagrams.front(id).is_some() || shut.read, write: true, ended: shut.read && shut.write, unread: datagrams.failed(id), banded: true, shut: shut.read, urgent: false })
            }
            Target::Inet(id) if self.table.listeners().listening(id) => Ok(Ready { read: self.table.has_pending(id), write: false, ended: false, unread: false, banded: false, shut: false, urgent: false }),
            Target::Inet(id) if self.table.streams().holds(id) => Ok(self.table.streams().ready(id)?),
            Target::Inet(id) if matches!(self.table.attempts().of(id), Some(Attempt::Waiting { .. } | Attempt::Dialing { .. })) => Ok(Ready { read: false, write: false, ended: false, unread: false, banded: false, shut: false, urgent: false }),
            Target::Inet(id) if let Some(Attempt::Failed { told, .. }) = self.table.attempts().of(id) => Ok(Ready { read: true, write: true, ended: true, unread: !told, banded: false, shut: true, urgent: false }),
            // (xnu では、繋いでいない TCP は読めも書けもせず、切れてもいない)
            Target::Inet(_) if self.rules.manner == Manner::Xnu => Ok(Ready { read: false, write: false, ended: false, unread: false, banded: false, shut: false, urgent: false }),
            // (繋がっていない TCP は、書けて、切れている)
            Target::Inet(_) => Ok(Ready { read: false, write: true, ended: true, unread: false, banded: false, shut: false, urgent: false }),
            // (繋がっていない流れは、書けて、切れている)
            Target::Socket(id) => {
                let socket = self.table.socket_state(id)?;
                Ok(Ready { read: socket.shut.read, write: true, ended: socket.kind != SocketKind::Datagram || (socket.shut.read && socket.shut.write), unread: false, banded: true, shut: socket.shut.read, urgent: false })
            }
        }
    }

    /// 開いたものの `fstat`。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 木の中のものならその `stat`、パイプなら入っている量、外の口ならその番号 @test(every_case_answers_as_macos_did)
    pub fn stat_open(&self, fd: i32) -> Answer<Shown> {
        self.shown_target(self.table.located(fd)?.target)
    }

    /// 開いたものの指す先 `target` の `fstat`。
    pub(crate) fn shown_target(&self, target: Target) -> Answer<Shown> {
        match target {
            Target::Node(id) | Target::Fifo { node: id, .. } | Target::Terminal { node: id, .. } => Ok(Shown::Node(self.show(id)?)),
            Target::PipeRead(id) | Target::PipeWrite(id) => self.table.pipe_state(id),
            Target::Outside(outside) => Ok(Shown::Outside(outside)),
            Target::Socket(id) | Target::Inet(id) | Target::Route(id) => self.table.socket_shown(id),
            Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Process(_) | Target::Listener(_) => Ok(Shown::Anonymous),
            Target::Ring(id) => self.table.ring_shown(id),
        }
    }

    /// `from` 以上の空いた記述子で、同じ開いたものを分け合う。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、`from` が使えない番号なら `Refusal::Invalid`、空きが無ければ `Refusal::TooManyOpen`
    /// - 後: 空いていた最も小さい番号 @test(every_case_answers_as_macos_did)
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, i32, core::ops::RangeFrom<i32>, bool) -> Result<i32, Failure>)]
    pub fn duplicate(&mut self, fd: i32, core::ops::RangeFrom { start: from }: core::ops::RangeFrom<i32>, close_on_exec: bool) -> Answer<i32> {
        self.table.located(fd)?;
        if !self.table.is_number(from) {
            return Err(Refusal::Invalid.into());
        }
        let to = self.table.lowest(from)?;
        self.table.share(fd, to, close_on_exec)?;
        Ok(to)
    }

    /// 決めた番号で、同じ開いたものを分け合う。開いていた番号なら閉じてから。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、`to` が使えない番号なら `Refusal::BadDescriptor`
    /// - 後: `to` が `fd` と同じ開いたものを指す。同じ番号なら何もしない @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.store, self.table, self.tree — 置き場所の失敗か、内部の食い違いのときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    #[flux_rs::spec(fn(&mut Self, i32, Onto) -> Result<(), Failure>)]
    pub fn duplicate_to(&mut self, fd: i32, Onto(to): Onto) -> Answer<()> {
        self.table.located(fd)?;
        if !self.table.is_number(to) {
            return Err(Refusal::BadDescriptor.into());
        }
        if fd == to {
            return Ok(());
        }
        if self.table.is_open(to) {
            self.close(to)?;
        }
        self.table.share(fd, to, false)
    }

    /// `keep` の番号の他の、開いている記述子を全て閉じる。
    ///
    /// # 契約
    /// - 後: 残るのは `keep` の番号だけ @test(keeping_only_closes_the_rest)
    /// - 失敗: 変えうる self.store, self.table, self.tree — 置き場所の失敗か、内部の食い違いのときだけ
    pub fn keep_only(&mut self, keep: impl Fn(i32) -> bool) -> Answer<()> {
        for fd in self.table.numbers() {
            if !keep(fd) {
                self.close(fd)?;
            }
        }
        Ok(())
    }

    /// `exec` で閉じるか。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 閉じるなら真 @test(every_case_answers_as_macos_did)
    pub fn closes_on_exec(&self, fd: i32) -> Answer<bool> {
        self.table.closes_on_exec(fd)
    }

    /// `exec` で閉じるかを決める。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: `exec` で閉じるかは `close`。分け合う他の記述子は変わらない @test(every_case_answers_as_macos_did)
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, i32, bool) -> Result<(), Failure>)]
    pub fn set_close_on_exec(&mut self, fd: i32, close: bool) -> Answer<()> {
        self.table.set_close_on_exec(fd, close)
    }

    /// 開いたものの向きと状態。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 向きと、状態の旗と、書いたか @test(every_case_answers_as_macos_did)
    pub fn opened(&self, fd: i32) -> Answer<Opened> {
        Ok(self.table.description(fd)?.opened)
    }

    /// 状態の旗を変える。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 状態の旗は `status`。分け合う全ての記述子から見える @test(every_case_answers_as_macos_did)
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, i32, Status) -> Result<(), Failure>)]
    pub fn set_status(&mut self, fd: i32, status: Status) -> Answer<()> {
        let opened = &mut self.table.description_mut(fd)?.opened;
        let starts = status.has(Status::ASYNC) && !opened.status.has(Status::ASYNC);
        opened.status = status;
        if starts {
            self.signal_from(fd)?;
        }
        Ok(())
    }

    /// OS の層が開いたものに添えた旗 ([`crate::table::Opened::kept`]) を変える。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 添えた旗は `kept`。分け合う全ての記述子から見える @test(files_match_linux)
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, i32, u32) -> Result<(), Failure>)]
    pub fn set_kept(&mut self, fd: i32, kept: u32) -> Answer<()> {
        self.table.description_mut(fd)?.opened.kept = kept;
        Ok(())
    }

    /// 全てのプロセスの開いているソケットの様子。
    ///
    /// # 契約
    /// - 後: 作った順 @test(processes_behave_like_linux)
    #[must_use]
    pub fn sockets(&self) -> Vec<SocketRow> {
        self.table.sockets()
    }

    /// つながった流れか伝文のソケットの組を作る (Linux)。
    ///
    /// # 契約
    /// - 拒む: 記述子が二つ空いていなければ `Refusal::TooManyOpen`、macOS なら `Failure::Unmeasured`
    /// - 後: 互いに読み書きする二つの記述子 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.table — 内部の食い違いのときだけ @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, SocketKind, Status, bool) -> Result<(i32, i32), Failure>)]
    pub fn socket_pair(&mut self, kind: SocketKind, status: Status, close_on_exec: bool) -> Answer<(i32, i32)> {
        match self.rules.manner {
            Manner::Xnu => Err(Failure::Unmeasured(Case::Outside)),
            Manner::Linux => {
                let maker = self.credentials();
                self.table.socket_pair(kind, status, close_on_exec, maker)
            }
        }
    }

    /// 次に開く二つの記述子の番号。
    ///
    /// # 契約
    /// - 拒む: 空いていなければ `Refusal::TooManyOpen`
    /// - 後: 空いている小さい方から二つ @test(processes_behave_like_linux)
    pub fn free_pair(&self) -> Answer<(i32, i32)> {
        self.table.free_pair()
    }

    /// 組のソケットを指す記述子なら、読まずに一度に写せる塊の長さの上限。
    ///
    /// # 契約
    /// - 後: 組でなければ `None` @test(processes_behave_like_linux)
    #[must_use]
    pub fn socket_piece(&self, fd: i32) -> Option<usize> {
        self.table.paired(fd).map(|_| local::CHUNK)
    }

    /// ソケットの、送って相手が読んでいない量 (`TIOCOUTQ`)。
    ///
    /// # 契約
    /// - 拒む: 相手が読み残している間は、塊の実の大きさで決まるので `Failure::Unmeasured`
    /// - 後: つながっていないか、読み終えていれば 0 @test(processes_behave_like_linux)
    pub fn unsent(&self, fd: i32) -> Answer<usize> {
        if let Target::Socket(id) = self.table.description(fd)?.target
            && self.table.mail().holds(id)
        {
            return Ok(self.table.mail().unsent(id)?);
        }
        match self.table.paired(fd) {
            Some(id) => Ok(self.table.pairs().unsent(id)?),
            None => Ok(0),
        }
    }

    /// `kind` の、相手の無いソケットを作る (Linux)。
    ///
    /// # 契約
    /// - 拒む: 記述子が空いていなければ `Refusal::TooManyOpen`、macOS なら `Failure::Unmeasured`
    /// - 後: 読み書きできる記述子。旗は `status` と `close_on_exec` @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.table — 内部の食い違いのときだけ @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, SocketKind, Status, bool) -> Result<i32, Failure>)]
    pub fn socket(&mut self, kind: SocketKind, status: Status, close_on_exec: bool) -> Answer<i32> {
        match self.rules.manner {
            Manner::Xnu => Err(Failure::Unmeasured(Case::Outside)),
            Manner::Linux => self.table.socket(kind, status, close_on_exec),
        }
    }

    /// 記述子のソケットの種類。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、ソケットでなければ `Refusal::NotSocket`
    /// - 後: 作ったときの種類 @test(processes_behave_like_linux)
    pub fn socket_kind(&self, fd: i32) -> Answer<SocketKind> {
        match self.table.description(fd)?.target {
            Target::Socket(id) => Ok(self.table.socket_state(id)?.kind),
            Target::Inet(id) => self.table.internet_kind(id),
            Target::Route(_) => Ok(SocketKind::Datagram),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => Err(Refusal::NotSocket.into()),
        }
    }

    /// パイプを作る。
    ///
    /// # 契約
    /// - 拒む: 記述子が二つ空いていなければ `Refusal::TooManyOpen`
    /// - 後: 読む側と書く側の記述子 @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.table — 内部の食い違いのときだけ @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self) -> Result<(i32, i32), Failure>)]
    pub fn pipe(&mut self) -> Answer<(i32, i32)> {
        self.table.pipe(self.tree.now())
    }
}

#[cfg(test)]
mod tests;
