//! 読み書き。

use crate::store::ContentId;
use crate::{Answer, Case, Failure, Files, Manner, Reading, Refusal};
use crate::bound::Reception;
use crate::counter::COUNT_LEN;
use crate::shown::SocketKind;
use crate::store::Store;
use crate::table::{Status, Target};
use crate::tree::{Body, NodeId};

use super::{after, place, stored};

impl<S: Store> Files<S> {
    /// 開いたファイルの、内容の番号。
    pub(super) fn content(&self, id: NodeId) -> Answer<ContentId> {
        match self.tree.node(id)?.body {
            Body::File => Ok(id.content()),
            Body::Directory(_) => Err(Refusal::IsDirectory.into()),
            Body::Link(_) | Body::Magic(_) => Err(Refusal::NotPermitted.into()),
            // (装置の読み書きは、OS の層が `device` で見分けて行う。長さは変えられない)
            Body::Device(_) | Body::Fifo | Body::Socket | Body::Namespace(_) => Err(Refusal::Invalid.into()),
            // (内容は OS の層が作る。作らない読み方は、まだ確かめていない使い方)
            Body::Told(..) => Err(Failure::Unmeasured(Case::Processes)),
        }
    }

    /// 今の位置から読み、位置を進める。
    ///
    /// # 契約
    /// - 拒む: 読めない記述子なら `Refusal::BadDescriptor`、読めない種類か、待つ必要があれば `Refusal`、外の口なら `Failure::Unmeasured`
    /// - 後: 読んだ長さ。0 は終わり @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.store, self.table, self.tree, out — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    #[flux_rs::spec(fn(&mut Self, i32, &mut [u8]) -> Result<usize, Failure>)]
    pub fn read(&mut self, fd: i32, out: &mut [u8]) -> Answer<usize> {
        let description = self.table.description(fd)?;
        if !description.opened.access.reads() {
            return Err(Refusal::BadDescriptor.into());
        }
        match description.target {
            Target::Node(id) => {
                let content = self.content(id)?;
                let count = self.store.read(content, place(description.offset)?, out).map_err(stored)?;
                self.table.description_mut(fd)?.offset = after(description.offset, count)?;
                if count > 0 {
                    self.read_through(fd)?;
                }
                // (macOS は、一バイトも頼まなければ、読んだことにしない)
                if !(out.is_empty() && self.rules.reading == Reading::Deferred) {
                    self.noticed(id, description.opened.status)?;
                }
                Ok(count)
            }
            Target::PipeRead(id) | Target::PipeWrite(id) => {
                // (macOS は、何も無くても読んだ時刻を残す)
                if self.rules.reading == Reading::Deferred {
                    self.table.stamp_pipe(id, false, self.tree.now())?;
                }
                self.table.take(id, out, &self.rules)
            }
            Target::Fifo { node, pipe, .. } => {
                let count = self.table.take(pipe, out, &self.rules)?;
                if count > 0 {
                    self.noticed(node, description.opened.status)?;
                }
                Ok(count)
            }
            Target::Terminal { .. } | Target::Ring(_) => Err(Refusal::Invalid.into()),
            Target::Outside(_) => Err(Failure::Unmeasured(Case::Outside)),
            Target::Socket(id) if !out.is_empty() && self.table.mail().holds(id) => Ok(self.receive(fd, out, Reception::default())?.copied),
            Target::Socket(_) if self.table.paired(fd).is_some() => {
                // (添えて届いた開いたものは、`read` では受け取れずに閉じる)
                let (count, carried) = self.read_carrying(fd, out)?;
                self.release(carried)?;
                Ok(count)
            }
            // (何も頼まなければ、繋がっていなくても 0)
            Target::Socket(_) if out.is_empty() && self.rules.manner == Manner::Linux => Ok(0),
            // (何も頼まなければ 0。繋がっていない TCP の読みは ENOTCONN)
            Target::Inet(_) | Target::Route(_) if out.is_empty() => Ok(0),
            Target::Inet(id) if self.table.internet_kind(id)? == SocketKind::Datagram => Ok(self.datagram_receive(fd, out, Reception::default())?.copied),
            Target::Inet(_) => self.internet_receive(fd, out, false),
            Target::Route(_) => Ok(self.route_receive(fd, out, Reception::default())?.0),
            Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Process(_) | Target::Listener(_) => {
                let Some(room) = out.first_chunk_mut::<COUNT_LEN>() else { return Err(Refusal::Invalid.into()) };
                *room = self.take_count(fd)?.to_le_bytes();
                Ok(COUNT_LEN)
            }
            Target::Socket(id) => Err(self.outside(match self.table.socket_state(id)?.kind {
                SocketKind::Stream => Refusal::Invalid,
                SocketKind::Packet => Refusal::NotConnected,
                SocketKind::Datagram => Refusal::WouldBlock,
            })),
        }
    }

    /// パイプの先頭のページに残っている内容を写す。読んだことにはしない。
    ///
    /// # 契約
    /// - 拒む: パイプの読む側でなければ `Refusal::BadDescriptor`、待つ必要があれば `Refusal::WouldBlock`
    /// - 後: 写した長さ。書く側の無い空のパイプなら 0 @test(pipes_match_linux)
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&Self, i32, &mut [u8]) -> Result<usize, Failure>)]
    pub fn look(&self, fd: i32, out: &mut [u8]) -> Answer<usize> {
        let description = self.table.description(fd)?;
        match description.target {
            Target::PipeRead(id) => self.table.look(id, out),
            Target::Socket(id) if self.table.paired(fd).is_some() => Ok(self.table.pairs().look(id, out)?),
            Target::Fifo { pipe, .. } if description.opened.access.reads() => self.table.look(pipe, out),
            Target::Inet(id) if self.table.streams().holds(id) => Ok(self.table.streams().peek(id, out)?),
            Target::PipeWrite(_) | Target::Node(_) | Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Fifo { .. } | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => Err(Refusal::BadDescriptor.into()),
        }
    }

    /// 位置を決めて読む。今の位置は変わらない。
    ///
    /// # 契約
    /// - 拒む: 読めない記述子なら `Refusal::BadDescriptor`、位置の無いものなら `Refusal::NotSeekable`、負の位置なら `Refusal::Invalid`
    /// - 後: 読んだ長さ @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.store, self.tree, out — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    #[flux_rs::spec(fn(&mut Self, i32, &mut [u8], i64) -> Result<usize, Failure>)]
    pub fn read_at(&mut self, fd: i32, out: &mut [u8], offset: i64) -> Answer<usize> {
        let count = self.peek_at(fd, out, offset)?;
        if count > 0 {
            self.read_through(fd)?;
        }
        if !(out.is_empty() && self.rules.reading == Reading::Deferred) {
            self.notice(fd)?;
        }
        Ok(count)
    }

    /// 位置を決めて読む。読んだ時刻は残さない (OS の層が、後で [`Files::notice`] を呼ぶ)。
    ///
    /// # 契約
    /// - 拒む: [`Files::read_at`] と同じ
    /// - 後: 読んだ長さ @test(times_match_linux)
    /// - 失敗: 変えうる self.store, out — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    #[flux_rs::spec(fn(&mut Self, i32, &mut [u8], i64) -> Result<usize, Failure>)]
    pub fn peek_at(&mut self, fd: i32, out: &mut [u8], offset: i64) -> Answer<usize> {
        self.located(fd, offset)?;
        let description = self.table.description(fd)?;
        if !description.opened.access.reads() {
            return Err(Refusal::BadDescriptor.into());
        }
        let id = self.seekable(description.target)?;
        let at = place(offset)?;
        let content = self.content(id)?;
        self.store.read(content, at, out).map_err(stored)
    }

    /// 開いたものを読んだことを残す。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 木の中のもので、残さない印が無ければ、読んだ時刻は [`crate::Times`] の決まりの通り @test(times_match_linux)
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, i32) -> Result<(), Failure>)]
    pub fn notice(&mut self, fd: i32) -> Answer<()> {
        let description = self.table.description(fd)?;
        let (target, status) = (description.target, description.opened.status);
        match target {
            Target::Node(id) | Target::Fifo { node: id, .. } | Target::Terminal { node: id, .. } => self.noticed(id, status),
            Target::PipeRead(_) | Target::PipeWrite(_) | Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) => Ok(()),
        }
    }

    /// 読んだことを、残さない印が無ければ残す。
    pub(super) fn noticed(&mut self, id: NodeId, status: Status) -> Answer<()> {
        if status.has(Status::QUIET) { Ok(()) } else { self.tree.accessed(id, self.rules.reading) }
    }
}
